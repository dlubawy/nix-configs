//! Shared functionality for `nixos-passwd` and `nixos-mkpasswd`.
//!
//! These tools manage a per-user password hash file (`$HOME/.shadow`, or
//! `/persist/$HOME/.shadow` on "erase your darlings" style systems) which
//! NixOS consumes through `users.users.<name>.hashedPasswordFile`. This makes
//! mutable users work on systems where the root directory (and thus
//! `/etc/shadow`) is erased on every reboot.

use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead, Write};
use std::os::fd::{AsRawFd, RawFd};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Absolute path to the `mkpasswd` binary, baked in at build time by Nix
/// (see `env.MKPASSWD_PATH` in default.nix). Falling back to a `$PATH` lookup
/// only makes sense outside of Nix (e.g. while developing), so it is kept as
/// a convenience rather than a supported runtime path.
const BAKED_MKPASSWD: Option<&str> = option_env!("MKPASSWD_PATH");

fn mkpasswd_program() -> &'static str {
    BAKED_MKPASSWD.unwrap_or("mkpasswd")
}

/// Run `mkpasswd(1)` with the given arguments and return its output with any
/// trailing newlines removed.
pub fn run_mkpasswd(args: &[&str]) -> Result<String, String> {
    let program = mkpasswd_program();
    let output = Command::new(program)
        .args(args)
        .output()
        .map_err(|e| format!("failed to run {}: {}", program, e))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!(
            "{} failed with {}{}",
            program,
            output.status,
            if stderr.trim().is_empty() {
                String::new()
            } else {
                format!(": {}", stderr.trim())
            }
        ));
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    Ok(stdout.trim_end_matches(['\n', '\r']).to_string())
}

/// Create a password hash for `password` using the default mkpasswd method.
pub fn mkpasswd_hash(password: &str) -> Result<String, String> {
    run_mkpasswd(&[password])
}

/// Re-hash `password` with the salt extracted from an existing hash so the
/// result can be compared against it (see `confirm_current_password`).
pub fn mkpasswd_verify(salt: &str, password: &str) -> Result<String, String> {
    run_mkpasswd(&["-S", salt, password])
}

/// Extract the salt string from a crypt(3) hash so it can be passed to
/// `mkpasswd -S`. E.g. `$y$j9T$<salt>$<hash>` -> `$y$j9T$<salt>$`.
///
/// Everything up to (and including) the segment before the final hash is part
/// of the salt, so this works for all glibc/libxcrypt formats (yescrypt,
/// sha512crypt, bcrypt, ...).
pub fn extract_salt(hash: &str) -> Option<String> {
    let parts: Vec<&str> = hash.split('$').collect();
    // A well-formed hash starts with '$' and has at least $id$salt$hash.
    if parts.len() < 4 || !parts[0].is_empty() {
        return None;
    }
    Some(format!("{}$", parts[..parts.len() - 1].join("$")))
}

/// Resolve the shadow file location: `/persist/$HOME/.shadow` when a
/// `/persist` mount is present, otherwise `$HOME/.shadow`.
pub fn shadow_file_path() -> Result<PathBuf, String> {
    let home = std::env::var("HOME").map_err(|_| "$HOME is not set")?;
    if home.is_empty() {
        return Err("$HOME is not set".to_string());
    }
    // $HOME is normally an absolute path, so concatenate like the original
    // script ("/persist/$HOME/.shadow") rather than using Path::join, which
    // would drop the /persist prefix when given an absolute path.
    if Path::new("/persist").is_dir() {
        let dir = format!("/persist{home}");
        if !Path::new(&dir).is_dir() {
            return Err(format!("{dir} dir does not exist"));
        }
        Ok(PathBuf::from(format!("{dir}/.shadow")))
    } else {
        if !Path::new(&home).is_dir() {
            return Err(format!("{home} dir does not exist"));
        }
        Ok(PathBuf::from(format!("{home}/.shadow")))
    }
}

/// Guard that restores the terminal attributes on drop.
struct TermiosGuard {
    fd: RawFd,
    old: libc::termios,
}

impl Drop for TermiosGuard {
    fn drop(&mut self) {
        unsafe {
            libc::tcsetattr(self.fd, libc::TCSADRAIN, &self.old);
        }
    }
}

fn disable_echo(fd: RawFd) -> Result<TermiosGuard, String> {
    let mut old: libc::termios = unsafe { std::mem::zeroed() };
    if unsafe { libc::tcgetattr(fd, &mut old) } != 0 {
        return Err(format!("tcgetattr failed: {}", io::Error::last_os_error()));
    }
    let mut new = old;
    // Keep canonical mode (line based input, like bash's `read`), just stop
    // echoing the characters.
    new.c_lflag &= !libc::ECHO;
    if unsafe { libc::tcsetattr(fd, libc::TCSADRAIN, &new) } != 0 {
        return Err(format!("tcsetattr failed: {}", io::Error::last_os_error()));
    }
    Ok(TermiosGuard { fd, old })
}

fn strip_trailing_newline(line: String) -> String {
    line.trim_end_matches(['\n', '\r']).to_string()
}

/// Read a single password line without echoing.
///
/// Input is taken from `$stdin` when it is a terminal, otherwise from
/// `/dev/tty`, and finally falls back to plain (echoing) stdin so that piped
/// input keeps working. Returns `Ok(None)` on end of input.
pub fn read_password_line(prompt: &str) -> Result<Option<String>, String> {
    // Case 1: stdin is a terminal (the normal interactive case).
    if unsafe { libc::isatty(libc::STDIN_FILENO) } == 1 {
        let _guard = disable_echo(libc::STDIN_FILENO)?;
        eprint!("{}", prompt);
        io::stderr()
            .flush()
            .map_err(|e| format!("failed to write prompt: {}", e))?;
        let mut line = String::new();
        let n = io::stdin()
            .read_line(&mut line)
            .map_err(|e| format!("failed to read password: {}", e))?;
        if n == 0 {
            return Ok(None);
        }
        writeln!(io::stdout()).map_err(|e| format!("failed to write to stdout: {}", e))?;
        return Ok(Some(strip_trailing_newline(line)));
    }

    // Case 2: stdin is not a terminal, but we still have a controlling tty.
    if let Ok(tty) = OpenOptions::new().read(true).write(true).open("/dev/tty") {
        let fd = tty.as_raw_fd();
        let _guard = disable_echo(fd)?;
        let mut buf_reader = io::BufReader::new(tty);
        tty_write(fd, prompt)?;
        let mut line = String::new();
        let n = buf_reader
            .read_line(&mut line)
            .map_err(|e| format!("failed to read password: {}", e))?;
        if n == 0 {
            return Ok(None);
        }
        tty_write(fd, "\n")?;
        return Ok(Some(strip_trailing_newline(line)));
    }

    // Case 3: no terminal available at all (e.g. piped input). No prompt and
    // no echo control are possible, mirroring bash's `read -p` behavior which
    // only prints a prompt when reading from a terminal.
    let mut line = String::new();
    let n = io::stdin()
        .read_line(&mut line)
        .map_err(|e| format!("failed to read password: {}", e))?;
    if n == 0 {
        return Ok(None);
    }
    Ok(Some(strip_trailing_newline(line)))
}

fn tty_write(fd: RawFd, s: &str) -> Result<(), String> {
    let mut written = 0;
    while written < s.len() {
        let n = unsafe {
            libc::write(
                fd,
                s.as_ptr().add(written) as *const libc::c_void,
                s.len() - written,
            )
        };
        if n <= 0 {
            return Err(format!(
                "failed to write to /dev/tty: {}",
                io::Error::last_os_error()
            ));
        }
        written += n as usize;
    }
    Ok(())
}

/// Prompt for a new password and a confirmation of it.
pub fn prompt_new_password() -> Result<String, String> {
    let password = read_password_line("Password:")?
        .ok_or_else(|| "no password provided (end of input)".to_string())?;
    let check = read_password_line("Confirm password:")?
        .ok_or_else(|| "no password provided (end of input)".to_string())?;
    if password != check {
        return Err("Passwords do not match!".to_string());
    }
    Ok(password)
}

/// Verify the user's current password against `stored_hash` by re-hashing it
/// with the stored salt.
pub fn confirm_current_password(shadow_file: &Path, stored_hash: &str) -> Result<(), String> {
    let salt = extract_salt(stored_hash).ok_or_else(|| {
        format!(
            "could not parse a salt from the stored password hash (is {} corrupted?)",
            shadow_file.display()
        )
    })?;
    let current = read_password_line("Current password:")?
        .ok_or_else(|| "no password provided (end of input)".to_string())?;
    let computed = mkpasswd_verify(&salt, &current)?;
    if computed != stored_hash {
        return Err("Current password doesn't match".to_string());
    }
    Ok(())
}

/// Write `content` to `path` atomically by writing a temporary file in the
/// same directory and renaming it over the target. The file is created with
/// mode 0600.
pub fn write_file_atomic(path: &Path, content: &str) -> Result<(), String> {
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(".shadow");
    let tmp = dir.join(format!(".{}.tmp.{}", file_name, std::process::id()));

    let result = (|| -> Result<(), String> {
        let mut f = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&tmp)
            .map_err(|e| format!("failed to create {}: {}", tmp.display(), e))?;
        f.write_all(content.as_bytes())
            .map_err(|e| format!("failed to write {}: {}", tmp.display(), e))?;
        fs::rename(&tmp, path).map_err(|e| {
            format!(
                "failed to move {} to {}: {}",
                tmp.display(),
                path.display(),
                e
            )
        })
    })();

    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

/// The immutable flag (see FS_IMMUTABLE_FL in linux/fs.h).
const FS_IMMUTABLE_FL: u32 = 0x00000010;

/// Set or clear the immutable flag (chattr +i/-i) on `path`.
///
/// Done in-process with the FS_IOC_SETFLAGS ioctl so that the capability
/// granted to this binary by the security wrapper (cap_linux_immutable) is
/// used directly; a `chattr` child process would not inherit it.
pub fn set_immutable(path: &Path, immutable: bool) -> Result<(), String> {
    let file = File::open(path).map_err(|e| format!("failed to open {}: {}", path.display(), e))?;
    let fd = file.as_raw_fd();

    let mut flags: u32 = 0;
    unsafe {
        if libc::ioctl(fd, libc::FS_IOC_GETFLAGS, &mut flags) < 0 {
            return Err(format!(
                "failed to read the flags of {}: {}",
                path.display(),
                io::Error::last_os_error()
            ));
        }
        if immutable {
            flags |= FS_IMMUTABLE_FL;
        } else {
            flags &= !FS_IMMUTABLE_FL;
        }
        if libc::ioctl(fd, libc::FS_IOC_SETFLAGS, &flags) < 0 {
            let e = io::Error::last_os_error();
            let hint = if e.kind() == io::ErrorKind::PermissionDenied {
                "\nHint: this requires cap_linux_immutable. Run the wrapped binary from \
                 /run/wrappers/bin (see security.wrappers.nixos-passwd), not the bare \
                 copy from the Nix store."
            } else {
                ""
            };
            return Err(format!(
                "failed to set the immutable flag on {}: {}{}",
                path.display(),
                e,
                hint
            ));
        }
    }
    Ok(())
}
