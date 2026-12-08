{ pkgs, ... }:

pkgs.rustPlatform.buildRustPackage {
  pname = "nixos-password";
  version = "0.1.0";

  src = ./.;

  cargoLock = {
    lockFile = ./Cargo.lock;
  };

  # The binaries invoke mkpasswd(1) as a subprocess to hash passwords. The
  # absolute store path is baked in at build time so they never have to rely
  # on $PATH at runtime (the security wrapper sanitizes the environment).
  env.MKPASSWD_PATH = "${pkgs.mkpasswd}/bin/mkpasswd";

  # Keep mkpasswd in this package's closure; the path above is embedded in
  # the compiled binaries.
  buildInputs = [ pkgs.mkpasswd ];

  meta = {
    description = "Manage per-user password hashes in $HOME/.shadow for NixOS systems that wipe /etc on reboot";
    longDescription = ''
      nixos-passwd and nixos-mkpasswd manage a per-user shadow file ($HOME/.shadow, or
      /persist/$HOME/.shadow when using "erase your darlings" style persistence) which is
      consumed by NixOS through users.users.<name>.hashedPasswordFile. This allows mutable
      users on systems where the root directory (and thus /etc/shadow) is erased on every
      reboot.

      nixos-passwd must be run through its security wrapper (/run/wrappers/bin/nixos-passwd),
      which grants it cap_linux_immutable so it can lock the shadow file with the immutable
      flag (chattr +i/-i). Both binaries are compiled Rust executables, as required by the
      security.wrappers integrity checks.
    '';
    homepage = "https://github.com/dlubawy/nix-configs";
    license = pkgs.lib.licenses.mit;
    platforms = pkgs.lib.platforms.linux;
    mainProgram = "nixos-passwd";
  };
}
