# Custom packages, that can be defined similarly to ones from nixpkgs
# You can build them using 'nix build .#example'
system:
let
  allPackages = {
    aarch64-darwin = pkgs: {
      # example = pkgs.callPackage ./example { };
      fuse-t = pkgs.callPackage ./fuse-t { };
      fuse-ext2 =
        let
          base = pkgs.callPackage ./fuse-ext2 { };
        in
        base.overrideAttrs (
          _:
          import ../overlays/fuse-ext2 {
            prev = pkgs // {
              fuse-ext2 = base;
            };
            final = pkgs // {
              fuse-t = pkgs.callPackage ./fuse-t { };
            };
          }
        );
    };
    aarch64-linux = pkgs: {
      iwinfo-lite = pkgs.callPackage ./iwinfo-lite { };
      hostap-wpa3 = pkgs.callPackage ./hostap-wpa3 { };
      hostapd-roamer = pkgs.callPackage ./hostapd-roamer { };
      prometheus-nf-conntrack = pkgs.callPackage ./prometheus-nf-conntrack { };
      prometheus-iwinfo = pkgs.callPackage ./prometheus-iwinfo { };
      prometheus-networkctl = pkgs.callPackage ./prometheus-networkctl { };
      nixos-password = pkgs.callPackage ./nixos-password { };
      zfs-local-backup = pkgs.callPackage ./zfs-local-backup { };
    };
    x86_64-linux = pkgs: {
      nixos-password = pkgs.callPackage ./nixos-password { };
      zfs-local-backup = pkgs.callPackage ./zfs-local-backup { };
    };
    wasm32-wasi = _: { };
    wasm32-wasip1 = _: { };
  };
in
if builtins.hasAttr system allPackages then
  allPackages.${system}
else
  builtins.abort "Unsupported system '${system}' for pkgs. Supported systems: ${builtins.concatStringsSep ", " (builtins.attrNames allPackages)}"
