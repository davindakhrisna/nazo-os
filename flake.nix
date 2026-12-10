{
  description = "nazo-os development environment";

  inputs = {
    nixpkgs.url = "github:nixos/nixpkgs/nixos-unstable";
    rust-overlay = {
      url = "github:oxalica/rust-overlay";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  outputs = {
    nixpkgs,
    rust-overlay,
    ...
  }: let
    systems = [
      "x86_64-linux"
      "aarch64-linux"
      "x86_64-darwin"
      "aarch64-darwin"
    ];
    forAllSystems = f:
      nixpkgs.lib.genAttrs systems (
        system:
          f (import nixpkgs {
            inherit system;
            overlays = [(import rust-overlay)];
          })
      );
  in {
    devShells = forAllSystems (pkgs: let

      rustToolchain = pkgs.rust-bin.nightly.latest.default.override {
        extensions = [
          "rust-src"
          "rust-analyzer"
          "clippy"
          "rustfmt"
          "llvm-tools"
        ];
        targets = ["x86_64-unknown-none"];
      };

      linuxOnly = pkgs.lib.optional (!pkgs.stdenv.hostPlatform.isDarwin);
    in {
      default = pkgs.mkShell {
        packages =
          [
            rustToolchain
            pkgs.qemu
          ]
          ++ linuxOnly pkgs.limine;

        RUST_SRC_PATH = "${rustToolchain}/lib/rustlib/src/rust/library";
        OVMF_CODE = "${pkgs.qemu}/share/qemu/edk2-x86_64-code.fd";
        LIMINE_DIR = pkgs.lib.optionalString (!pkgs.stdenv.hostPlatform.isDarwin) "${pkgs.limine}/share/limine";

        shellHook = ''
          export CARGO_HOME="$PWD/.direnv/cargo"
          mkdir -p "$CARGO_HOME"
          echo "⚡ [nazo-os dev environment]"
          echo "  • Rust: $(rustc --version 2>/dev/null || echo 'ready')"
          echo "  • Cargo: $(cargo --version 2>/dev/null || echo 'ready')"
          echo "  • QEMU: $(qemu-system-x86_64 --version 2>/dev/null | head -n1 || echo 'missing')"
        '';
      };
    });
  };
}
