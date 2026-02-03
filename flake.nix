{
  description = "The alpha-input Project";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    utils.url = "github:numtide/flake-utils";
  };

  outputs = { self, nixpkgs, utils }:
    utils.lib.eachDefaultSystem (system:
      let
        pkgs = import nixpkgs {
          inherit system;
          config.allowUnfree = true;
        };
      in
      {
        devShells.default = pkgs.mkShell.override {
          stdenv = pkgs.clangStdenv;
        } {
          nativeBuildInputs = with pkgs; [
            pkg-config
          ];
          buildInputs = with pkgs; [
            # Python environment
            (python3.withPackages (ps: with ps; [
              numpy
              torch
              onnxruntime
              onnx
              #awq
              #huggingface_hub
              transformers
              optimum[onnxruntime]
              lmdb
              tqdm
            ]))

            # Rust environment
            rustc
            cargo
            rustfmt
            clippy
            rust-analyzer

            # C++ environment
            clang
            ninja
            cmake
            libcxx

            # Rime C++ dependens
            boost
            glog
            leveldb
            marisa
            opencc
            yaml-cpp
            gtest
          ];

          # Environment variable setting
          shellHook = ''
          '';
          # or
          env = {
            #RUST_SRC_PATH = pkgs.rustPlatform.rustLibSrc;
            PKG_CONFIG_PATH="${pkgs.openssl.dev}/lib/pkgconfig";
          };
        };
      }
    );
}
