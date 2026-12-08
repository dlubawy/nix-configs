//! Shared functionality for `nixos-passwd` and `nixos-mkpasswd`.
//!
//! These tools manage a per-user password hash file (`$HOME/.shadow`, or
//! `/persist/$HOME/.shadow` on "erase your darlings" style systems) which
//! NixOS consumes through `users.users.<name>.hashedPasswordFile`. This makes
//! mutable users work on systems where the root directory (and thus
//! `/etc/shadow`) is erased on every reboot.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::os::fd::{AsRawFd, RawFd};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::ptr;
use std::sync::atomic::{AtomicPtr, Ordering};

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
/// For most formats (yescrypt, sha512crypt, md5crypt, ...) everything up to
/// and including the segment before the final hash is the salt. Bcrypt is the
/// exception: its final field holds the 22-character salt followed directly
/// by the digest, so only that 22-character prefix is the salt.
pub fn extract_salt(hash: &str) -> Option<String> {
    let parts: Vec<&str> = hash.split('$').collect();
    // A well-formed hash starts with '$' and has at least $id$salt$hash.
    if parts.len() < 4 || !parts[0].is_empty() {
        return None;
    }
    let id = parts[1];
    if id == "2a" || id == "2b" || id == "2y" {
        // Bcrypt ($2a$/$2b$/$2y$): $<id>$<cost>$<22-char salt><digest>.
        let tail = parts[3];
        if tail.len() < 22 {
            return None;
        }
        return Some(format!("{}${}", parts[..3].join("$"), &tail[..22]));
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

/// The terminal attributes of the currently active password prompt (if any).
///
/// Published by `disable_echo` so that the SIGTERM handler below can restore
/// them before the process is killed. At most one prompt is active at a time,
/// and only the main thread writes this slot (the signal handler merely
/// interrupts it), so an atomic pointer is sufficient.
static ACTIVE_TERMIOS: AtomicPtr<TermiosState> = AtomicPtr::new(ptr::null_mut());

struct TermiosState {
    fd: RawFd,
    old: libc::termios,
}

/// SIGTERM handler: restore the terminal attributes of an active password
/// prompt, then re-raise SIGTERM with the default disposition so that the
/// process actually terminates. Only async-signal-safe calls are used.
extern "C" fn sigterm_handler(_signum: libc::c_int) {
    unsafe {
        if let Some(state) = ACTIVE_TERMIOS.load(Ordering::SeqCst).as_ref() {
            libc::tcsetattr(state.fd, libc::TCSADRAIN, &state.old);
        }
    }
    unsafe {
        libc::signal(libc::SIGTERM, libc::SIG_DFL);
        libc::kill(libc::getpid(), libc::SIGTERM);
    }
}

/// Prepare signal handling for interactive password prompts:
///
/// - SIGINT is ignored so Ctrl+C cannot kill the process before terminal
///   attributes are restored (default-disposition signals exit without running
///   destructors). This mirrors the original script's `trap '' SIGINT`; use
///   Ctrl+D to abort.
/// - SIGTERM restores an active prompt's terminal attributes and re-raises
///   itself, so killing the tool mid-prompt cannot leave echo disabled.
pub fn setup_signal_handling() {
    unsafe {
        libc::signal(libc::SIGINT, libc::SIG_IGN);
        libc::signal(
            libc::SIGTERM,
            sigterm_handler as *const () as libc::sighandler_t,
        );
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
        // Unpublish the saved state so a later SIGTERM cannot restore stale
        // attributes.
        let published = ACTIVE_TERMIOS.swap(ptr::null_mut(), Ordering::SeqCst);
        if !published.is_null() {
            unsafe {
                drop(Box::from_raw(published));
            }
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
    // Publish the saved attributes so a SIGTERM arriving while the prompt is
    // active can restore them (see sigterm_handler).
    let state = Box::into_raw(Box::new(TermiosState { fd, old }));
    let previous = ACTIVE_TERMIOS.swap(state, Ordering::SeqCst);
    if !previous.is_null() {
        // A prompt was already active; drop its saved state. In practice this
        // cannot happen because prompts are strictly sequential.
        unsafe {
            drop(Box::from_raw(previous));
        }
    }
    Ok(TermiosGuard { fd, old })
}

fn strip_trailing_newline(line: String) -> String {
    line.trim_end_matches(['\n', '\r']).to_string()
}

/// Whether stdin is attached to a terminal.
pub fn stdin_is_tty() -> bool {
    unsafe { libc::isatty(libc::STDIN_FILENO) != 0 }
}

/// Read a single password line without echoing.
///
/// When stdin is a terminal (the normal interactive case), the prompt is
/// shown and echo is disabled while reading, like `read -s`. Otherwise the
/// line is read from plain stdin with no prompt, mirroring bash's `read -p`
/// which only prints a prompt when input comes from a terminal; this keeps
/// piped passwords (e.g. `printf 'pw\n' | nixos-mkpasswd`) working even when
/// the process has a controlling TTY. Returns `Ok(None)` on end of input.
pub fn read_password_line(prompt: &str) -> Result<Option<String>, String> {
    // stdin is a terminal (the normal interactive case).
    if stdin_is_tty() {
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

    // stdin is not a terminal (pipe, redirected file, /dev/null, ...): read
    // from it directly. No prompt and no echo control are possible in this
    // case; deliberately do NOT fall back to the controlling TTY here, as
    // that would ignore piped input whenever one is present.
    let mut line = String::new();
    let n = io::stdin()
        .read_line(&mut line)
        .map_err(|e| format!("failed to read password: {}", e))?;
    if n == 0 {
        return Ok(None);
    }
    Ok(Some(strip_trailing_newline(line)))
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

    // create_new guarantees we never clobber an existing file (e.g. a stale
    // temp file left by an earlier crashed run whose PID was reused). If this
    // fails, the path belongs to something else and must not be deleted.
    let mut f = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&tmp)
        .map_err(|e| format!("failed to create {}: {}", tmp.display(), e))?;

    let result = (|| -> Result<(), String> {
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

    // Only remove the temp file when this invocation created it (i.e. a step
    // after creation failed).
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extract_salt_yescrypt() {
        assert_eq!(
            extract_salt("$y$j9T$ROpLpvWQU5PgYqUdObpdB0$nRnXnn6hGYUrhvfb"),
            Some("$y$j9T$ROpLpvWQU5PgYqUdObpdB0$".to_string())
        );
    }

    #[test]
    fn extract_salt_sha512() {
        assert_eq!(
            extract_salt("$6$saltsalt$abcdef0123456789abcdef0123456789"),
            Some("$6$saltsalt$".to_string())
        );
    }

    #[test]
    fn extract_salt_bcrypt_uses_salt_prefix_only() {
        // The final field is <22-char salt><digest>; only the prefix is salt.
        assert_eq!(
            extract_salt("$2b$12$7JxZHX00BSd5r7FQBhTmx.zJOVpkEczdQf8zn8hTAn1c9WgrW7JK2"),
            Some("$2b$12$7JxZHX00BSd5r7FQBhTmx.".to_string())
        );
    }

    #[test]
    fn extract_salt_bcrypt_2a() {
        assert_eq!(
            extract_salt("$2a$05$abcdefghijklmnopqrstuvWxYz0123456789ABCDEFGHijklmno"),
            Some("$2a$05$abcdefghijklmnopqrstuv".to_string())
        );
    }

    #[test]
    fn extract_salt_rejects_malformed() {
        assert_eq!(extract_salt("no-dollar-hash"), None);
        assert_eq!(extract_salt("$y$"), None);
        assert_eq!(extract_salt("$2b$12$tooshort"), None);
    }

    #[test]
    fn write_file_atomic_keeps_preexisting_tmp() {
        let dir = std::env::temp_dir().join(format!("wfa-keep-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let target = dir.join(".shadow");
        // Same name the production code derives for this target and PID.
        let stale = dir.join(format!(".{}.tmp.{}", ".shadow", std::process::id()));
        fs::write(&stale, "sentinel").unwrap();

        // Creation must fail (path already exists) and the pre-existing file
        // must be left untouched.
        assert!(write_file_atomic(&target, "new content").is_err());
        assert_eq!(fs::read_to_string(&stale).unwrap(), "sentinel");
        assert!(!target.exists());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn write_file_atomic_success_leaves_no_tmp() {
        let dir = std::env::temp_dir().join(format!("wfa-ok-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let target = dir.join(".shadow");

        assert!(write_file_atomic(&target, "hash\n").is_ok());
        assert_eq!(fs::read_to_string(&target).unwrap(), "hash\n");
        assert_eq!(dir.read_dir().unwrap().count(), 1);

        let _ = fs::remove_dir_all(&dir);
    }
}
