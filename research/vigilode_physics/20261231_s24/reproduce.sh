#!/usr/bin/env bash
# Usage: bash reproduce.sh [--native]. No modifications to the checked-in results.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$here/../../.." && pwd)
work=$(mktemp -d "${TMPDIR:-/tmp}/vigilode-physics-s24.XXXXXXXX")
echo "new results: $work"
export OMP_NUM_THREADS=1 RAYON_NUM_THREADS=1 OPENBLAS_NUM_THREADS=1 PYTHONDONTWRITEBYTECODE=1
cd "$here"
sha256sum -c results/SHA256SUMS --quiet
if [[ ${1:-} == --native ]];then
  cd "$repo"
  export CARGO_BUILD_JOBS=${CARGO_BUILD_JOBS:-3}
  args=(--locked --offline --profile measurement -p rodas5p-integrators)
  cargo test "${args[@]}" --example physics_s24 -- --test-threads=1
  cargo build "${args[@]}" --example physics_s24
  target=$(cargo metadata --offline --locked --no-deps --format-version 1 | python3 -c 'import sys,json;print(json.load(sys.stdin)["target_directory"])')
  cd "$work"
  for m in polar positive periodic periodic8 thomson;do
    "$target/measurement/examples/physics_s24" "$m" > "$m.csv"
  done
elif [[ $# == 0 ]];then
  cp results/{polar,positive,periodic,periodic8,thomson}.csv "$work/"
  python3 - "$work" <<'PY'
import numpy as np,sys
from pathlib import Path
with np.load('results/impulses.npz',allow_pickle=False) as a:
    for g in (1,2,3):
        for n in (8,16,32):
            name=f"positive_{g}_{n}"
            a[name].astype('<f8').tofile(Path(sys.argv[1])/(name+'.bin'))
PY
else
  echo 'only --native or no arguments are supported' >&2
  exit 2
fi
python3 "$here/jones.py"
python3 "$here/verify.py" "$work"
python3 - "$work" "$here/results" <<'PY'
from pathlib import Path
import sys, csv, numpy as np
d,r=map(Path,sys.argv[1:])
for p in sorted(d.glob("*.csv")):
    def read(a):
        with a.open() as f:return list(csv.reader(f))
    a,b=read(p),read(r/p.name)
    if len(a)!=len(b) or a[0]!=b[0]:raise ValueError(p)
    for i,(x,y) in enumerate(zip(a,b)):
        if len(x)!=len(y):raise ValueError(p)
        for key,v,w in zip(a[0],x,y):
            if v==w or key in ['rhs','iters']:continue
            if key in ['g','d','n','l','m','L','q','t','nu','steps','case','budget','p','k','n_mu','n_phi','lmax']:raise ValueError((p,i,key))
            if not np.isclose(float(v),float(w),atol=1e-10,rtol=1e-8):raise ValueError((p,i,key,v,w))
    print('matched',p.name,len(a)-1)
PY
