set -eu
tag=$1
dir="$CARGO_TARGET_DIR/$tag/deps"
one() { test "$#" = 1 && test -f "$1" || return 1; printf "%s" "$1"; }
v=$(one "$dir"/libvigilode-*.rlib)
z=$(one "$dir"/libserde_json-*.rlib)
c=$(one "$dir"/librodas5p_core-*.rlib)
i=$(one "$dir"/librodas5p_integrators-*.rlib)
flags=()
if test "$tag" = measurement; then flags=(-C opt-level=3 -C panic=abort); fi
rustc --edition=2024 "${flags[@]}" -L "dependency=$dir" --extern "vigilode=$v" --extern "serde_json=$z" --extern "rodas5p_core=$c" --extern "rodas5p_integrators=$i" "$R/stage.rs" -o "$P/stage-$tag"
timeout 150 "$P/stage-$tag" >"$P/stage-$tag.jsonl" 2>"$P/stage-$tag.err"
sha256sum "$v" "$z" "$c" "$i" "$P/stage-$tag" "$P/stage-$tag.jsonl"
