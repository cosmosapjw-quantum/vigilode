set -eu
tag=$1
dir="$CARGO_TARGET_DIR/$tag/deps"
one() { test "$#" = 1 && test -f "$1" || return 1; printf "%s" "$1"; }
v=$(one "$dir"/libvigilode-*.rlib)
z=$(one "$dir"/libserde_json-*.rlib)
flags=()
if test "$tag" = measurement; then flags=(-C opt-level=3 -C panic=abort); fi
rustc --edition=2024 "${flags[@]}" -L "dependency=$dir" --extern "vigilode=$v" --extern "serde_json=$z" "$R/$2.rs" -o "$P/$2-$tag"
timeout 150 "$P/$2-$tag" >"$P/$2-$tag.csv" 2>"$P/$2-$tag.err"
sha256sum "$v" "$z" "$P/$2-$tag" "$P/$2-$tag.csv"
