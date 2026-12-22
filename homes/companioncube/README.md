# Steam Deck (companioncube)

Standalone home-manager configuration for the Steam Deck.

## Installation

1. [Install Nix](https://nix.dev/install-nix#install-nix)

   ```bash
   curl --proto '=https' --tlsv1.2 -L https://nixos.org/nix/install | sh -s -- --daemon
   ```

1. Install home-manager

   ```bash
   nix run --extra-experimental-features 'flakes nix-command' home-manager/master -- init --switch
   ```

1. Build and activate the configuration:

   ```bash
   home-manager switch --extra-experimental-features 'flakes nix-command' --flake github:dlubawy/nix-configs/main#drew@companioncube
   ```

## Updates

To update the configuration:

```bash
home-manager switch --flake github:dlubawy/nix-configs/main#drew@companioncube
```
