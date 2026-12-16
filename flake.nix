{
  inputs = {
    naersk.url = "github:nix-community/naersk/master";
    nixpkgs.url = "github:NixOS/nixpkgs/nixpkgs-unstable";
    utils.url = "github:numtide/flake-utils";
    rust-overlay = {
      url = "github:oxalica/rust-overlay";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  outputs =
    {
      self,
      nixpkgs,
      utils,
      naersk,
      rust-overlay,
    }:
    utils.lib.eachDefaultSystem (
      system:
      let
        pkgs = import nixpkgs {
          inherit system;
          overlays = [ rust-overlay.overlays.default ];
          config = {
            allowUnsupportedSystem = true;
          };
        };
        crossPkgs = pkgs.pkgsCross.mingwW64;
        rustToolchain = pkgs.rust-bin.stable.latest.default.override {
          targets = [
            "x86_64-pc-windows-gnu"
            "x86_64-unknown-linux-gnu"
          ];
        };
        naersk-lib = pkgs.callPackage naersk {
          cargo = rustToolchain;
          rustc = rustToolchain;
        };
        package = naersk-lib.buildPackage {
          src = ./.;
          meta.mainProgram = "ground-storage";
        };
      in
      {
        packages.default = package;
        devShell =
          with pkgs;
          mkShell {
            packages = [
              rustToolchain
              pre-commit
            ];

            buildInputs = [
              crossPkgs.stdenv.cc
            ];

            RUST_SRC_PATH = rustPlatform.rustLibSrc;

            # All this bs for windows cross compilation
            CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER = "${crossPkgs.stdenv.cc}/bin/x86_64-w64-mingw32-gcc";
            CC_x86_64_pc_windows_gnu = "${crossPkgs.stdenv.cc}/bin/x86_64-w64-mingw32-gcc";
            AR_x86_64_pc_windows_gnu = "${crossPkgs.stdenv.cc}/bin/x86_64-w64-mingw32-ar";
            CFLAGS_x86_64_pc_windows_gnu = "-I${crossPkgs.windows.pthreads}/include";
            CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUSTFLAGS = "-Lnative=${crossPkgs.windows.pthreads}/lib";
          };
      }
    )
    // {
      nixosModules.default =
        {
          lib,
          config,
          pkgs,
          ...
        }:
        let
          package = self.packages.${pkgs.stdenv.system}.default;
        in
        {
          options = {
            programs.ground-storage = {
              openFirewall = lib.mkOption {
                type = lib.types.bool;
                default = true;
              };
              enable = lib.mkEnableOption "Ground storage";
              service = lib.mkEnableOption "Systemd service";
            };
          };
          config = lib.mkIf config.programs.ground-storage.enable {
            networking.firewall = lib.mkMerge [
              (lib.mkIf config.programs.ground-storage.openFirewall {
                allowedTCPPorts = [ 8000 ];
              })
              # UPnP discovery replies come from port 1900 to an ephemeral
              # port, so they are new inbound packets. Match on the source
              # port rather than the destination port.
              (lib.mkIf
                (config.programs.ground-storage.openFirewall && config.networking.firewall.backend == "iptables")
                {
                  extraCommands = ''
                    ip46tables -A nixos-fw -p udp --sport 1900 -j nixos-fw-accept
                  '';
                }
              )
              (lib.mkIf
                (config.programs.ground-storage.openFirewall && config.networking.firewall.backend == "nftables")
                {
                  extraInputRules = "udp sport 1900 accept";
                }
              )
            ];
            environment.systemPackages = [
              package
            ];

            systemd.user.services = {
              ground-storage = {
                description = "Ground storage server";
                after = [ "monado.service" ];
                wantedBy = [ "monado.service" ];
                partOf = [ "monado.service" ];
                unitConfig.ConditionUser = "!root";
                serviceConfig = {
                  ExecStart = lib.getExe package;
                  Restart = "on-abnormal";
                };
              };
            };
          };
        };
    };
}
