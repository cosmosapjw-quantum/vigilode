#!/usr/bin/env bash
set -euo pipefail
root=$1
tag=$2
src=$3
name=$4
shift 4
dep=$root/target/$tag/deps
flags=()
if [[ "$tag" == measurement ]]; then flags=(-C opt-level=3 -C panic=abort); fi
for lib in vigilode serde_json rodas5p_integrators rodas5p_core; do
  libs=("$dep/lib$lib"-*.rlib)
  [[ ${#libs[@]} == 1 && -f ${libs[0]} ]] || { echo "bad library set: $lib" >&2; exit 2; }
  flags+=(--extern "$lib=${libs[0]}")
done
rustc --edition 2024 "${flags[@]}" -L "dependency=$dep" "$src" -o "$root/$name-$tag" "$@"
sha256sum "$src" "$root/$name-$tag" "$dep"/lib{vigilode,serde_json,rodas5p_integrators,rodas5p_core}-*.rlib >"$root/$name-$tag.sha"
