{
  description = "cmlf: The mail filter family: the Sieve filing rules of the mailboxes. Deployed through nixmail.";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs =
    { self, nixpkgs }:
    let
      lib = nixpkgs.lib;
      systems = [
        "x86_64-linux"
        "aarch64-linux"
      ];
      forAll = f: lib.genAttrs systems (s: f s nixpkgs.legacyPackages.${s});

      # stdlib-only Python: each package program is a script with its interpreter in the shebang.
      package =
        pkgs:
        pkgs.runCommand "cmlf"
          {
            nativeBuildInputs = [ pkgs.python3 ];
            meta = {
              description = "The mail filter family: the Sieve filing rules of the mailboxes.";
              license = lib.licenses.lgpl3Plus;
              mainProgram = "cmlf-sieve-apply";
            };
          }
          ''
            install -Dm755 ${./tools}/cmlf-sieve-apply $out/bin/cmlf-sieve-apply
            install -Dm755 ${./tools}/cmlf-rule-gen $out/bin/cmlf-rule-gen
            install -Dm644 ${./rules}/plusaddress-autofolder.sieve $out/share/cmlf/plusaddress-autofolder.sieve
            patchShebangs $out/bin
            install -Dm644 ${./COPYING} $out/share/licenses/cmlf/COPYING
            install -Dm644 ${./COPYING.LESSER} $out/share/licenses/cmlf/COPYING.LESSER
          '';
    in
    {
      packages = forAll (
        _: pkgs: {
          default = package pkgs;
          cmlf = package pkgs;
        }
      );

      checks = forAll (
        _: pkgs: {
          tool-tests =
            pkgs.runCommand "cmlf-test-tools" { nativeBuildInputs = [ pkgs.python3 ]; }
              ''
                cp -r ${./tools} ./tools
                cp -r ${./tests} ./tests
                chmod -R u+w .
                export HOME=$PWD
                set -o pipefail
                for t in tests/sieve-apply.test.py tests/rule-gen.test.py; do
                  python3 -I "$t"
                done 2>&1 | tee ./log
                cp ./log $out
              '';
        }
      );

      formatter = forAll (_: pkgs: pkgs.nixfmt-rfc-style);
    };
}
