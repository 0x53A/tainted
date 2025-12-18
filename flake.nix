{
  description = "Tainted - NixOS mutable state backup tool";
  
  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    flake-utils.url = "github:numtide/flake-utils";
  };
  
  outputs = { self, nixpkgs, flake-utils }:
    flake-utils.lib.eachDefaultSystem (system:
      let
        pkgs = nixpkgs.legacyPackages.${system};
        
        cargoToml = builtins.fromTOML (builtins.readFile ./Cargo.toml);
        
        tainted = pkgs.rustPlatform.buildRustPackage {
          pname = cargoToml.package.name;
          version = cargoToml.package.version;
          
          src = ./.;
          
          cargoLock = {
            lockFile = ./Cargo.lock;
          };
          
          nativeBuildInputs = [ pkgs.pkg-config ];
          
          meta = with pkgs.lib; {
            description = "Backup NixOS mutable state (non-nix-store files)";
            homepage = "https://github.com/yourusername/tainted";
            license = licenses.mit; # adjust as needed
            maintainers = [];
            mainProgram = "tainted";
          };
        };
      in
      {
        packages = {
          default = tainted;
          tainted = tainted;
        };
        
        apps.default = {
          type = "app";
          program = "${tainted}/bin/tainted";
        };
        
        devShells.default = pkgs.mkShell {
          buildInputs = with pkgs; [
            cargo
            rustc
            rust-analyzer
            clippy
            rustfmt
            pkg-config
          ];
        };
      }
    ) // {
      # NixOS module for easy integration
      nixosModules.default = { config, pkgs, lib, ... }: {
        options.programs.tainted = {
          enable = lib.mkEnableOption "tainted, a NixOS mutable state backup tool";
        };
        
        config = lib.mkIf config.programs.tainted.enable {
          environment.systemPackages = [ self.packages.${pkgs.system}.default ];
        };
      };
    };
}