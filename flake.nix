{
  description = "Declarative architecture diagrams in KDL";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixpkgs-unstable";

  outputs =
    { self, nixpkgs, ... }:
    let
      forAllSystems = nixpkgs.lib.genAttrs [
        "aarch64-darwin"
        "aarch64-linux"
        "x86_64-linux"
      ];
      # Stamp the binary with the flake revision and its commit time, so
      # builds stay reproducible. A dirty tree reports "<rev>-dirty".
      short = builtins.substring 0 7;
      commit =
        if self ? rev then
          short self.rev
        else if self ? dirtyRev then
          "${short self.dirtyRev}-dirty"
        else
          "unknown";
      d = self.lastModifiedDate or "19700101000000";
      at = start: len: builtins.substring start len d;
      buildDate = "${at 0 4}-${at 4 2}-${at 6 2}T${at 8 2}:${at 10 2}:${at 12 2}Z";
    in
    {
      packages = forAllSystems (system: rec {
        sceno = nixpkgs.legacyPackages.${system}.callPackage ./nix/package.nix {
          inherit commit buildDate;
        };
        default = sceno;
      });

      formatter = forAllSystems (system: nixpkgs.legacyPackages.${system}.nixfmt);
    };
}
