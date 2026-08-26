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
        naersk-lib = pkgs.callPackage naersk { };
        rustToolchain = pkgs.rust-bin.stable.latest.default.override {
          targets = [
            "x86_64-pc-windows-gnu"
            "x86_64-unknown-linux-gnu"
          ];
        };
      in
      {
        defaultPackage = naersk-lib.buildPackage ./.;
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
    );
}
