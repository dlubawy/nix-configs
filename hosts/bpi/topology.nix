{
  lib,
  config,
  ...
}:
let
  inherit (config.lib.topology) mkDevice mkInternet mkConnection;
  homeDomain = config.homeDomain;
in
{
  topology = {
    enable = true;
    nodes = {
      internet = mkInternet {
        connections = mkConnection "bpi" "sfp1";
      };
      laptop = mkDevice "Laptop" {
        interfaceGroups = [ [ "wifi" ] ];
        interfaces.wifi = {
          addresses = [ "192.168.20.10" ];
          mac = "10:e1:8e:81:62:34";
          physicalConnections = [
            (mkConnection "bpi" "wlan0.20")
            (mkConnection "bpi" "wlan1.20")
          ];
        };
        icon = "devices.laptop";
      };
      gamingPC = mkDevice "👾 Gaming PC" {
        interfaceGroups = [ [ "wifi" ] ];
        interfaces.wifi = {
          addresses = [ "192.168.20.11" ];
          mac = "08:b4:d2:6b:5e:0e";
          physicalConnections = [
            (mkConnection "bpi" "wlan0.20")
            (mkConnection "bpi" "wlan1.20")
          ];
        };
      };
      printer = mkDevice "🖨️ Printer" {
        interfaceGroups = [ [ "wifi" ] ];
        connections.wifi = mkConnection "bpi" "wlan0-1.30";
        interfaces.wifi = {
          addresses = [ "192.168.30.10" ];
          mac = "c8:d9:d2:e8:38:6a";
        };
      };
      tv = mkDevice "📺 TV" {
        interfaceGroups = [ [ "wifi" ] ];
        interfaces = {
          wifi = {
            addresses = [ "192.168.30.11" ];
            mac = "c2:08:44:c7:48:a9";
            physicalConnections = [
              (mkConnection "bpi" "wlan0.30")
              (mkConnection "bpi" "wlan1.30")
            ];
          };
          wifi2 = {
            addresses = [ "192.168.30.12" ];
            mac = "d8:e3:5e:52:16:9a";
            physicalConnections = [
              (mkConnection "bpi" "wlan0.30")
              (mkConnection "bpi" "wlan1.30")
            ];
          };
        };
      };
      guestTV = mkDevice "📺 Guest TV" {
        interfaceGroups = [ [ "wifi" ] ];
        interfaces = {
          wifi = {
            addresses = [ "192.168.30.13" ];
            mac = "a6:9e:70:0a:3f:7a";
            physicalConnections = [
              (mkConnection "bpi" "wlan0.30")
              (mkConnection "bpi" "wlan1.30")
            ];
          };
        };
      };
      iot = mkDevice "🤖 IoT Devices" {
        interfaceGroups = [ [ "wifi" ] ];
        connections.wifi = mkConnection "bpi" "wlan0-1.30";
        interfaces.wifi = {
          addresses = [ "dhcp" ];
        };
      };
      guests = mkDevice "⚠️ Guest Devices" {
        interfaceGroups = [ [ "wifi" ] ];
        interfaces.wifi = {
          addresses = [ "dhcp" ];
          physicalConnections = [
            (mkConnection "bpi" "wlan0.40")
            (mkConnection "bpi" "wlan1.40")
          ];
        };
      };
      phone = mkDevice "📱 Phone" {
        interfaceGroups = [
          [ "wifi" ]
          [ "vpn" ]
        ];
        connections.vpn = mkConnection "tailscale" "lan";
        interfaces.vpn = {
          virtual = true;
          addresses = [ "dhcp" ];
        };
        interfaces.wifi = {
          addresses = [ "dhcp" ];
          physicalConnections = [
            (mkConnection "bpi" "wlan0.20")
            (mkConnection "bpi" "wlan1.20")
          ];
        };
      };
      soundbar = mkDevice "🔊 Soundbar" {
        interfaceGroups = [
          [ "wifi" ]
        ];
        connections.wifi = mkConnection "bpi" "wlan0-1.30";
        interfaces = {
          wifi = {
            addresses = [ "192.168.30.14" ];
            mac = "1c:ce:51:fc:f2:bc";
          };
        };
      };
      somfy = mkDevice "🪟 Somfy" {
        interfaceGroups = [
          [ "wifi" ]
        ];
        connections.wifi = mkConnection "bpi" "wlan0-1.30";
        interfaces = {
          wifi = {
            addresses = [ "192.168.30.15" ];
            mac = "70:4b:ca:47:f6:1c";
          };
        };
      };
      busy = mkDevice "⛔️ Busy" {
        interfaceGroups = [ [ "wifi" ] ];
        connections.wifi = mkConnection "bpi" "wlan0-1.30";
        interfaces = {
          wifi = {
            addresses = [ "192.168.30.16" ];
            mac = "0c:fa:22:00:ac:8e";
          };
        };
      };
    };

    networks = {
      lan = {
        name = "LAN Network";
        cidrv4 = "192.168.1.1/24";
      };
      dmz = {
        name = "DMZ Network";
        cidrv4 = "192.168.10.1/24";
      };
      user = {
        name = "User Network";
        cidrv4 = "192.168.20.1/24";
      };
      iot = {
        name = "IoT Network";
        cidrv4 = "192.168.30.1/24";
      };
      guest = {
        name = "Guest Network";
        cidrv4 = "192.168.40.1/24";
      };
    };

    self = {
      deviceType = lib.mkForce "router";
      hardware.info = "Banana Pi BPI-R3";

      interfaces = {
        sfp1 = { };
        sfp2 = { };
        lan1 = { };
        lan2 = { };
        lan3 = { };
        lan4 = { };

        br-lan.icon = "devices.switch";
        br-wan.icon = "devices.switch";

        "wlan0.20" = { };
        "wlan0.30" = { };
        "wlan0.40" = { };
        "wlan0-1.30" = { };
        "wlan1.20" = { };
        "wlan1.30" = { };
        "wlan1.40" = { };

        tailscale0 = {
          addresses = [ "dhcp" ];
          virtual = true;
          physicalConnections = [ (mkConnection "tailscale" "lan") ];
        };

        vl-lan = {
          network = "lan";
          icon = "interfaces.macvlan";
          sharesNetworkWith = [
            (x: lib.strings.hasSuffix ".99" x)
            (x: (lib.strings.hasPrefix "lan" x) && x != "lan1")
          ];
        };
        vl-dmz = {
          network = "dmz";
          icon = "interfaces.macvlan";
          sharesNetworkWith = [
            (x: lib.strings.hasSuffix ".10" x)
            (x: x == "sfp2" || x == "lan1")
          ];
        };
        vl-user = {
          network = "user";
          icon = "interfaces.macvlan";
          sharesNetworkWith = [
            (x: lib.strings.hasSuffix ".20" x)
          ];
        };
        vl-iot = {
          network = "iot";
          icon = "interfaces.macvlan";
          sharesNetworkWith = [
            (x: lib.strings.hasSuffix ".30" x)
          ];
        };
        vl-guest = {
          network = "guest";
          icon = "interfaces.macvlan";
          sharesNetworkWith = [
            (x: lib.strings.hasSuffix ".40" x)
          ];
        };
      };
      services = {
        loki = {
          hidden = true;
          details = {
            listen = {
              text = "${toString config.services.loki.configuration.common.ring.instance_addr}:${toString config.services.loki.configuration.server.http_listen_port}";
            };
          };
        };
        prometheus.hidden = true;
        adguardhome.info = "https://${homeDomain}/adguard";
      };
    };
  };
}
