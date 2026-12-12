set -eu
D=$CARGO_TARGET_DIR/debug/deps
one() { [ "$#" = 1 ] && [ -f "$1" ] || { echo "Expected exactly one rlib" >&2; exit 1; }; printf '%s' "$1"; }
V=$(one "$D"/libvigilode-*.rlib)
I=$(one "$D"/librodas5p_integrators-*.rlib)
C=$(one "$D"/librodas5p_core-*.rlib)
rustc --edition=2024 -L dependency="$D" --extern vigilode="$V" --extern rodas5p_integrators="$I" --extern rodas5p_core="$C" "$R/$1.rs" -o "$P/$1-$2"
timeout 150 "$P/$1-$2" >"$R/$1-$2.csv" 2>"$P/$1-$2.stderr"
