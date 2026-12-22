{ lib, ... }:
let
  inherit (lib) mkForce;
in
{
  imports = [
    ../../users/drew.nix
  ];

  nix-configs.users.drew.name = "droid";
  gui.enable = false;
  programs = {
    nixvim.plugins.image.enable = false;
    tmux = {
      shortcut = "b";
      extraConfig = mkForce ''
        set-option -sa terminal-features ',xterm*:RGB'
        set -gq allow-passthrough on

        # Allows prefix sending when in ssh session
        bind C-b send-keys C-Space

        bind | split-window -h -c "#{pane_current_path}"
        bind - split-window -v -c "#{pane_current_path}"
        bind c new-window -c "#{pane_current_path}"

        bind -n S-Left select-pane -L
        bind -n S-Right select-pane -R
        bind -n S-Up select-pane -U
        bind -n S-Down select-pane -D

        bind-key -T copy-mode-vi v send-keys -X begin-selection

        bind-key x kill-pane

        set-option -g focus-events on

        set -g extended-keys on
        set -g extended-keys-format csi-u
      '';
    };
  };
}
