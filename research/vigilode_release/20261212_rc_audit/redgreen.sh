set -eu
d=$CARGO_TARGET_DIR/debug/deps
one() { [ "$#" = 1 ] && [ -f "$1" ] || return 1; printf '%s' "$1"; }
V=$(one "$d"/libvigilode-*.rlib)
I=${I:-$(one "$d"/librodas5p_integrators-*.rlib)}
C=${C:-$(one "$d"/librodas5p_core-*.rlib)}
rustc --test --edition=2024 -L dependency="$d" --extern vigilode="$V" --extern rodas5p_integrators="$I" --extern rodas5p_core="$C" "$R/mass_range_regression.rs" -o "$P/rg-$1"
rc=0
timeout 90 "$P/rg-$1" --test-threads=1 >"$R/rg-$1.log" 2>&1 || rc=$?
if [ "$1" = base ]; then
  test "$rc" = 101 && grep -q '0 passed; 4 failed' "$R/rg-$1.log" || { cat "$R/rg-$1.log";exit 1; }
else
  test "$rc" = 0 && grep -q '4 passed; 0 failed' "$R/rg-$1.log" || { cat "$R/rg-$1.log";exit 1; }
fi
tail -3 "$R/rg-$1.log"
