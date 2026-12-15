{
  lib,
  pkgs,
  config,
  ...
}:
let
  cfg = config.gui.programs.qtpass;
  # When launched from the GUI, qtpass does not inherit SSH_AUTH_SOCK from
  # the shell profile, so git over ssh with a yubikey fails unless we point
  # it at the gpg-agent ssh socket ourselves. Since nixpkgs 26.11, Qt apps
  # are wrapped with a C binary wrapper (makeBinaryWrapper) that does not
  # support `--run`, so use `--set-default` instead of the old overlay's
  # `--run "export SSH_AUTH_SOCK=..."`. `--set-default` keeps any agent
  # socket already present in the environment (e.g. from a terminal).
  qtpass = pkgs.qtpass.overrideAttrs (old: {
    qtWrapperArgs = [
      "--set"
      "SSH_AUTH_SOCK"
      "${config.home.homeDirectory}/.gnupg/S.gpg-agent.ssh"
      "--suffix"
      "PATH"
      ":"
      "${pkgs.lib.makeBinPath (
        builtins.attrValues {
          inherit (pkgs)
            git
            gnupg
            pass
            pwgen
            gopass
            qrencode
            ;
        }
      )}"
    ];
  });
in
{
  options = {
    gui.programs.qtpass.enable = lib.mkEnableOption "Enable QtPass";
  };

  config = lib.mkIf cfg.enable {
    home = {
      packages = [ qtpass ];

      sessionVariables = {
        GOPASS_GPG_OPTS = "--no-throw-keyids";
        PASSWORD_STORE_GPG_OPTS = "--no-throw-keyids";
      };
    };

    launchd.agents = lib.mkIf (pkgs.stdenv.hostPlatform.isDarwin) {
      launchctl = {
        enable = true;
        config = {
          RunAtLoad = true;
          ProgramArguments = [
            "sh"
            "-c"
            "launchctl setenv GOPASS_GPG_OPTS --no-throw-keyids"
          ];
        };
      };
    };
  };
}
