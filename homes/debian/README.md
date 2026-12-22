# Android Virtualization Framework (AVF) Linux Terminal (debian)

Standalone home-manager configuration for Android devices using the AVF Linux terminal.

This configuration is customized for the Android environment with:

- GUI applications disabled
- Terminal-only setup
- Custom tmux keybinding (prefix: `b` instead of `Space`)
- Nixvim image plugin disabled

## Installation

1. [Install Nix](https://nix.dev/install-nix#install-nix) on the AVF Linux terminal

   ```bash
   curl --proto '=https' --tlsv1.2 -L https://nixos.org/nix/install | sh -s -- --daemon
   ```

1. Install home-manager

   ```bash
   nix run --extra-experimental-features 'flakes nix-command' home-manager/master -- init --switch
   ```

1. Build and activate the configuration:

   ```bash
   home-manager switch --extra-experimental-features 'flakes nix-command' --flake github:dlubawy/nix-configs/main#droid@debian
   ```

## Updates

To update the configuration:

```bash
home-manager switch --flake github:dlubawy/nix-configs/main#droid@debian
```
