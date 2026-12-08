//! Manage the per-user shadow file: change, lock and unlock the password
//! hash that NixOS reads via `users.users.<name>.hashedPasswordFile`.
//!
//! This binary is meant to be run through its security wrapper
//! (`/run/wrappers/bin/nixos-passwd`), which grants it `cap_linux_immutable`
//! so it can lock the shadow file with the immutable flag (chattr +i/-i).

use std::fs;
use std::path::Path;
use std::process::ExitCode;

fn help_text(shadow_file: &Path) -> String {
    format!(
        "Manages passwords in the user's personal shadow file: {}.\n\
         \n\
         Usage:\n\
         \x20 nixos-passwd [FLAGS]\n\
         \n\
         Args:\n\
         \x20 -h|--help, this help message\n\
         \x20 -l|--lock, lock the password\n\
         \x20 -L|--lock-ssh, lock the password and SSH logins\n\
         \x20 -u|--unlock, unlock a locked password\n\
         \n\
         Example:\n\
         \x20 nixos-passwd",
        shadow_file.display()
    )
}

fn main() -> ExitCode {
    // Resolve the shadow file before parsing arguments, like the original
    // script did (the help text shows its location).
    let shadow_file = match nixos_password::shadow_file_path() {
        Ok(p) => p,
        Err(e) => fail(&e),
    };

    // Ignore SIGINT so an interrupt cannot leave the shadow file unlocked or
    // half-written, and handle SIGTERM so a prompt's terminal state is
    // restored before termination (see setup_signal_handling for details).
    nixos_password::setup_signal_handling();

    let mut lock = false;
    let mut lock_ssh = false;
    let mut unlock = false;

    for arg in std::env::args().skip(1) {
        match arg.as_str() {
            "-h" | "--help" => {
                println!("{}", help_text(&shadow_file));
                return ExitCode::SUCCESS;
            }
            "-l" | "--lock" => lock = true,
            "-L" | "--lock-ssh" => lock_ssh = true,
            "-u" | "--unlock" => unlock = true,
            _ => {
                eprintln!("Unknown option {}", arg);
                return ExitCode::FAILURE;
            }
        }
    }

    if shadow_file.is_file() {
        let content = match fs::read_to_string(&shadow_file) {
            Ok(c) => c,
            Err(e) => fail(&format!("failed to read {}: {}", shadow_file.display(), e)),
        };
        // wc -m counts characters; a locked file only contains '*' or '!'.
        if content.chars().count() > 1 {
            let stored_hash = content.trim_end_matches(['\n', '\r']);
            if let Err(e) = nixos_password::confirm_current_password(&shadow_file, stored_hash) {
                fail(&e);
            }
        } else if !unlock {
            fail("Password is locked");
        }
        if let Err(e) = nixos_password::set_immutable(&shadow_file, false) {
            fail(&e);
        }
    }

    if lock && !lock_ssh {
        // '*' disables password logins but leaves other auth (e.g. SSH keys)
        // working.
        write_marker(&shadow_file, "*");
    } else if lock_ssh {
        // '!' locks the account entirely, including SSH key logins.
        write_marker(&shadow_file, "!");
    } else {
        match change_password(&shadow_file) {
            Ok(()) => {}
            Err(e) => {
                // The previous hash (if any) is still in place; make sure the
                // file is locked again before reporting the failure.
                eprintln!("{}", e);
                if let Err(e2) = nixos_password::set_immutable(&shadow_file, true) {
                    eprintln!("{}", e2);
                }
                return ExitCode::FAILURE;
            }
        }
    }

    if shadow_file.is_file() {
        if let Err(e) = nixos_password::set_immutable(&shadow_file, true) {
            fail(&e);
        }
    } else {
        fail(&format!("Failed to create {}", shadow_file.display()));
    }
    ExitCode::SUCCESS
}

fn write_marker(shadow_file: &Path, marker: &str) {
    if let Err(e) = nixos_password::write_file_atomic(shadow_file, marker) {
        if shadow_file.is_file() {
            if let Err(lock_error) = nixos_password::set_immutable(shadow_file, true) {
                eprintln!("{}", lock_error);
            }
        }
        fail(&e);
    }
}

fn change_password(shadow_file: &Path) -> Result<(), String> {
    let password = nixos_password::prompt_new_password()?;
    let hash = nixos_password::mkpasswd_hash(&password)?;
    nixos_password::write_file_atomic(shadow_file, &hash)
}

fn fail(message: &str) -> ! {
    eprintln!("{}", message);
    std::process::exit(1);
}
