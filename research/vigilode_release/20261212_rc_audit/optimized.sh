set -eu
export P R=$(realpath "$R") CARGO_TARGET_DIR="$P/measurement" CARGO_BUILD_JOBS=4 RAYON_NUM_THREADS=1
for tag in base guard; do
  if test "$tag" = guard; then cd "$P/guard"; export CARGO_TARGET_DIR="$P/guard-measurement"; fi
  test ! -e "$CARGO_TARGET_DIR" || { echo "Require an empty target for each source"; exit 1; }
  timeout 540 cargo build --offline --locked --profile measurement -p vigilode --message-format=json >"$P/$tag.artifacts"
  python3 - "$P/$tag.artifacts" "$R/range.rs" "$P/opt-$tag" <<'PY'
import json,sys,subprocess,pathlib
libs={}
for line in open(sys.argv[1]):
    d=json.loads(line)
    if d.get("reason")=="compiler-artifact" and d["target"]["name"] in ("rodas5p_core","vigilode","rodas5p_integrators"):
        assert not d["fresh"] and pathlib.Path(d["target"]["src_path"]).is_relative_to(pathlib.Path.cwd()),d
        for f in d["filenames"]:
            if f.endswith(".rlib"):libs[d["target"]["name"]]=f
assert len(libs)==3,libs
argv=['rustc','--edition=2024','-C','opt-level=3','-C','panic=abort','-L','dependency='+str(pathlib.Path(libs['rodas5p_core']).parent)]
for k,v in libs.items():argv+=['--extern',k+'='+v]
print(argv)
subprocess.run(argv+[sys.argv[2],'-o',sys.argv[3]],check=True)
PY
  timeout 90 "$P/opt-$tag" >"$R/range-opt-$tag.csv" 2>"$P/opt-$tag.stderr"
  sha256sum "$P/opt-$tag" "$R/range-opt-$tag.csv"
done
