{
  pkgs,
  config,
  lib,
  ...
}:
let
  inherit (lib)
    mkEnableOption
    mkIf
    mkOption
    mkVMOverride
    replaceString
    types
    ;
in
{
  options = {
    build-vm = {
      enable = mkEnableOption "Enable build-vm configuration";
      system = mkOption {
        type = types.str;
        description = "Host system for `nixos-rebuild build-vm`";
        default = pkgs.stdenv.buildPlatform.system;
      };
      cores = mkOption {
        type = types.int;
        description = "CPU core count for VM";
        default = 2;
      };
      memorySize = mkOption {
        type = types.int;
        description = "Memory in MiB for VM";
        default = 4096;
      };
    };
  };
  config = {
    disko.imageBuilder = mkIf (pkgs.stdenv.hostPlatform.system != config.nixpkgs.hostPlatform.system) {
      enableBinfmt = true;
      pkgs = import pkgs.path {
        system = (replaceString "darwin" "linux" pkgs.stdenv.hostPlatform.system);
      };
      kernelPackages = import pkgs.path {
        system = (replaceString "darwin" "linux" pkgs.stdenv.hostPlatform.system).linuxPackages;
      };
    };
    virtualisation = mkIf config.build-vm.enable {
      vmVariant = {
        disko.zfs = {
          key.enable = mkVMOverride false;
        };
        virtualisation = {
          host.pkgs = import pkgs.path { system = config.build-vm.system; };
          memorySize = config.build-vm.memorySize;
          cores = config.build-vm.cores;
        };
      };

      vmVariantWithBootLoader = {
        disko.zfs = {
          key.enable = mkVMOverride false;
        };
      };

      vmVariantWithDisko = mkIf config.disko.enable {
        # Disko VM doesn't seem to allow '/persist' to be set so turn this off
        users.shadow.enable = mkVMOverride false;
        disko.zfs = {
          key.enable = mkVMOverride false;
          _rootFsOptions = mkVMOverride { };
        };
        virtualisation = {
          host.pkgs = import pkgs.path { system = config.build-vm.system; };
        };
      };
    };
  };
}
