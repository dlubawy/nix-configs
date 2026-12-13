{
  pkgs,
  lib,
  config,
  inputs,
  vars,
  ...
}:
let
  inherit (lib)
    mkEnableOption
    mkDefault
    mkIf
    ;
  systemName = config.networking.hostName;
in
{
  imports = [
    ./agenix.nix
    ./audit.nix
    ./disko.nix
    ./hyprland.nix
    ./nix.nix
    ./preservation.nix
    ./tailscale.nix
    ./users.nix
    ./virtualisation.nix
    inputs.nix-topology.nixosModules.default
    inputs.nixvim.nixosModules.nixvim
  ];

  options = {
    topology.enable = mkEnableOption "Enable system in topology view";
    boot.secure.enable = mkEnableOption ''
      Enables secure boot using limine (enable after `sudo sbctl create-keys`)
    '';
  };

  config = {
    assertions = [
      {
        assertion =
          (config.boot.secure.enable)
          -> (config.boot.loader.limine.enable && (!config.boot.loader.systemd-boot.enable));
        message = "When secure boot is enabled limine is enabled and systemd-boot is disabled";
      }
    ];

    environment = {
      systemPackages = builtins.attrValues { inherit (pkgs) sbctl; };
      shellAliases = mkIf (builtins.hasAttr "flake" vars) {
        "${systemName}" = "sudo nixos-rebuild switch --flake ${vars.flake}#${systemName}";
      };
    };

    boot = mkIf config.boot.secure.enable {
      loader.systemd-boot.enable = mkDefault false;
      loader.limine = {
        enable = mkDefault true;
        secureBoot.enable = true;
      };
    };

    security = {
      sudo.execWheelOnly = true;
    };

    programs = {
      nixvim = {
        enable = true;
        defaultEditor = true;
        nixpkgs.source = inputs.nixpkgs;
      };

      zsh = {
        enable = true;
        enableCompletion = true;
        enableBashCompletion = true;
        autosuggestions.enable = true;
        syntaxHighlighting.enable = true;
      };

      starship.enable = true;
    };

    networking = {
      networkmanager.enable = lib.mkDefault true;
      nftables.enable = lib.mkDefault true;
      useNetworkd = lib.mkDefault true;
    };

    systemd = {
      network = {
        enable = lib.mkDefault true;
        wait-online.enable = (config.systemd.network.enable && !config.networking.networkmanager.enable);
      };
    };

    system = {
      autoUpgrade = mkIf (builtins.hasAttr "flake" vars) {
        enable = lib.mkDefault true;
        flake = lib.mkDefault "${vars.flake}#${config.networking.hostName}";
        dates = lib.mkDefault "Mon *-*-* 01:01:00";
        allowReboot = lib.mkDefault true;
        rebootWindow = lib.mkDefault {
          lower = "01:00";
          upper = "05:00";
        };
      };
      etc.overlay.enable = true;
      stateVersion = "${vars.stateVersion}";
    };
  };
}
