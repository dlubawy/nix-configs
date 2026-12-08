//! Create a new NixOS password hash file (see `nixos-passwd` for the
//! interactive manager).

use std::path::PathBuf;
use std::process::ExitCode;

fn default_file() -> Result<String, String> {
    let home = std::env::var("HOME").map_err(|_| "$HOME is not set")?;
    if home.is_empty() {
        return Err("$HOME is not set".to_string());
    }
    Ok(format!("{}/.shadow", home))
}

fn help_text(file: &str) -> String {
    format!(
        "Create a new NixOS password hash file if it does not exist.\n\
         \n\
         Wraps mkpasswd to create a new password hash and then writes to a file NixOS can parse with 0600 set using chmod.\n\
         \n\
         Usage:\n\
         \x20 nixos-mkpasswd [FLAGS] [PASSWORD]\n\
         \n\
         Args:\n\
         \x20 -h|--help, this help message\n\
         \x20 -f|--file [FILE], file location to write to (default: {file})\n\
         \n\
         If no PASSWORD is given and stdin is not a terminal, the password is read from stdin (one line, no confirmation).\n\
         \n\
         Example:\n\
         \x20 nixos-mkpasswd\n\
         \x20 nixos-mkpasswd -f \"my-password-file\"\n\
         \x20 nixos-mkpasswd \"my-password\""
    )
}

fn main() -> ExitCode {
    // Ignore SIGINT so Ctrl+C during password entry cannot kill the process
    // before TermiosGuard::drop restores terminal echo (a default-disposition
    // signal exits without running destructors). This mirrors nixos-passwd
    // and the original script's `trap '' SIGINT`; use Ctrl+D to abort.
    unsafe {
        libc::signal(libc::SIGINT, libc::SIG_IGN);
    }

    let mut file: Option<String> = None;
    let mut password: Option<String> = None;

    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => {
                let file = match &file {
                    Some(f) => f.clone(),
                    None => default_file().unwrap_or_else(|_| "$HOME/.shadow".to_string()),
                };
                println!("{}", help_text(&file));
                return ExitCode::SUCCESS;
            }
            "-f" | "--file" => {
                if i + 1 >= args.len() {
                    eprintln!("option {} requires an argument", args[i]);
                    return ExitCode::FAILURE;
                }
                file = Some(args[i + 1].clone());
                i += 1;
            }
            arg if arg.starts_with('-') => {
                eprintln!("Unknown option {}", arg);
                return ExitCode::FAILURE;
            }
            arg => {
                // The first positional argument is the password, any further
                // ones are ignored (like the original script).
                if password.is_none() {
                    password = Some(arg.to_string());
                }
            }
        }
        i += 1;
    }

    let file: PathBuf = match &file {
        Some(f) => PathBuf::from(f),
        None => match default_file() {
            Ok(f) => PathBuf::from(f),
            Err(e) => fail(&e),
        },
    };

    let password = match password {
        Some(p) => p,
        None => {
            if nixos_password::stdin_is_tty() {
                // Interactive: prompt for the password and confirm it.
                match nixos_password::prompt_new_password() {
                    Ok(p) => p,
                    Err(e) => fail(&e),
                }
            } else {
                // Piped or redirected stdin: treat the first line as if it
                // had been passed as a positional argument (no prompt, no
                // confirmation).
                match nixos_password::read_password_line("") {
                    Ok(Some(p)) => p,
                    Ok(None) => fail("no password provided (end of input)"),
                    Err(e) => fail(&e),
                }
            }
        }
    };

    let hash = match nixos_password::mkpasswd_hash(&password) {
        Ok(h) => h,
        Err(e) => fail(&e),
    };

    if let Err(e) = nixos_password::write_file_atomic(&file, &hash) {
        fail(&e);
    }
    ExitCode::SUCCESS
}

fn fail(message: &str) -> ! {
    eprintln!("{}", message);
    std::process::exit(1);
}
