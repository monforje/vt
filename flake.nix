{
  description = "vt — Visual testing CLI for coding agents (Linux x86_64)";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
  };

  outputs = { self, nixpkgs }:
    let
      system = "x86_64-linux";
      pkgs = nixpkgs.legacyPackages.${system};
      cargoToml = builtins.fromTOML (builtins.readFile ./cli/Cargo.toml);
      vt = pkgs.rustPlatform.buildRustPackage {
        pname = cargoToml.package.name;
        version = cargoToml.package.version;
        src = ./.;
        cargoRoot = "cli";
        buildAndTestSubdir = "cli";
        cargoLock.lockFile = ./cli/Cargo.lock;
        meta = with pkgs.lib; {
          description = cargoToml.package.description;
          license = licenses.mit;
          platforms = [ system ];
          mainProgram = "vt";
        };
      };
    in
    {
      packages.${system} = {
        default = vt;
        vt = vt;
      };

      apps.${system}.default = {
        type = "app";
        program = "${vt}/bin/vt";
      };

      devShells.${system}.default = pkgs.mkShell {
        packages = with pkgs; [
          rustc
          cargo
          rustfmt
          clippy
          dpkg
        ];
      };
    };
}
