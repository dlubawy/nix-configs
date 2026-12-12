{
  pkgs,
  lib,
  config,
  inputs,
  vars,
  ...
}:
let
  homeDomain = config.homeDomain;
in
{
  imports = [
    inputs.nixos-sbc.nixosModules.boards.bananapi.bpir3
    inputs.nixos-sbc.nixosModules.default
    ./adguardhome.nix
    ./hardware.nix
    ./hostapd.nix
    ./kernel
    ./loki.nix
    ./network.nix
    ./nginx.nix
    ./prometheus.nix
    ./topology.nix
    ../../users/drew.nix
  ];

  options = {
    homeDomain = lib.mkOption {
      type = lib.types.str;
      description = "Domain name for the ACME cert";
      default = "home.andrewlubawy.com";
    };
    services.tailscale.relay.port = lib.mkOption {
      type = lib.types.int;
      description = "Peer relay port for tailscale";
      default = 40000;
    };
  };

  config = {
    # Disable incompatible configs
    networking.networkmanager.enable = lib.mkForce false;
    system.etc.overlay.enable = lib.mkForce false;
    systemd.sysusers.enable = lib.mkForce false;

    boot.initrd.systemd.services.pcieFixup = {
      wantedBy = [ "initrd-root-device.target" ];
      before = [ "initrd-root-device.target" ];
      after = [ "systemd-modules-load.service" ];
      unitConfig.DefaultDependencies = "no";
      serviceConfig.Type = "oneshot";
    };

    systemd = {
      # Watchdog to prevent router lockup
      settings.Manager = {
        KExecWatchdogSec = "5min";
        RebootWatchdogSec = "10min";
        RuntimeWatchdogSec = "30s";
      };
    };

    nix = {
      settings = {
        cores = 2;
        max-jobs = 2;
      };
    };

    sbc = {
      wireless.wifi.acceptRegulatoryResponsibility = true;
      version = "0.3";
    };

    swapDevices = [
      {
        device = "/swap/swapfile";
        size = 4096;
      }
    ];

    system.autoUpgrade = {
      dates = "Sat *-*-* 01:01:00";
      flake = "${vars.flake}#bpi";
    };

    home-manager.minimal = true;

    networking = {
      hostName = "bpi";
    };

    time.timeZone = "America/Los_Angeles";

    i18n.defaultLocale = "en_US.UTF-8";

    age = {
      secrets = {
        cloudflare-dns-token = {
          file = ../../secrets/cloudflare-dns-token.age;
        };
      };
    };

    security = {
      auditd.enable = true;
      acme = {
        acceptTerms = true;
        defaults = {
          email = "${vars.admin.email}";
          dnsResolver = "1.1.1.1:53";
        };
        certs = {
          "${homeDomain}" = {
            dnsProvider = "cloudflare";
            credentialFiles = {
              CLOUDFLARE_DNS_API_TOKEN_FILE = config.age.secrets.cloudflare-dns-token.path;
            };
          };
        };
      };
    };

    services = {
      openssh = {
        enable = true;
        settings = {
          PasswordAuthentication = false;
          KbdInteractiveAuthentication = false;
        };
        openFirewall = false;
      };

      tailscale = {
        enable = true;
        bootstrap = {
          enable = false;
          tags = [ "router" ];
        };
        ssh.enable = true;
        disableTaildrop = true;
        useRoutingFeatures = "server";
        extraUpFlags = [
          "--advertise-routes=192.168.1.1/32,192.168.10.0/24,192.168.30.0/24"
          "--advertise-exit-node"
          "--accept-dns=false"
        ];
        extraSetFlags = [
          "--relay-server-port=${builtins.toString config.services.tailscale.relay.port}"
        ];
      };
    };

    build-vm = {
      enable = true;
      system = "aarch64-darwin";
    };

    virtualisation.vmVariant = {
      boot.kernelPackages = lib.mkVMOverride (
        pkgs.linuxKernel.packagesFor pkgs.linuxKernel.kernels.linux_6_12
      );
    };
  };
}
