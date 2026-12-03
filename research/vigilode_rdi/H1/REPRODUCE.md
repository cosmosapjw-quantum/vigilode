# Reproduce H1

Use the H1 evidence commit on research/vigilode-rdi-h1-20261203. H0 evidence and its 34 recorded trajectories are already ancestors. Use Python 3.12 with NumPy 2.4.2, SciPy 1.17.0, mpmath 1.3.0 and SymPy 1.14.0. The harness itself uses Python's standard library. Host, toolchain, lockfile, example binaries and hashes are in BUILD_ENV.txt and BINARIES.sha256.

```bash
export CARGO_TARGET_DIR=/home/cosmosapjw/.cargo-targets/vigilode-rdi-h1-20261203
VENDOR=/home/cosmosapjw/vigilode-preserved/20261129-vr6c-scoped-delivery/extract/vigilode-scoped-rc2-offline/vendor
bash tools/cargo-offline.sh --vendor-dir "$VENDOR" build --frozen --profile measurement -j4 -p vigilode --example rdi_h1 --example rdi_h1_controls
replay_dir=$(mktemp -d)
bash research/vigilode_rdi/H1/replay.sh "$replay_dir"
bash tools/cargo-offline.sh --vendor-dir "$VENDOR" test --frozen --profile measurement -j4 -p rodas5p-core --test frg_imex_algebra_contracts -- --test-threads=1
bash tools/cargo-offline.sh --vendor-dir "$VENDOR" test --frozen --profile measurement -j4 -p rodas5p-integrators --test imex_rosenbrock_contracts -- --test-threads=1
```

The script serializes scientific and timing runs, sets a per-process 8 GiB address-space limit and 120 s timeout, and pins CPU 0 (override H1_CPU if needed). Compare scientific outputs, hashes of inputs, and numeric verdicts. Timing is an environmental observation. Inspect each mutation verifier status separately. Stronger exact stiff-limit classifications use the native coefficient payload. The additional four oracle integrity tests use the committed native fixture data.

For another autonomous two-component input:

```bash
echo '{"method":"ARK43","f":[[-2,1],[0,-3]],"g":[[0,-1],[2,0]],"y0":[2,-1],"h":0.125}' | "$CARGO_TARGET_DIR/measurement/examples/rdi_h1" --evaluate
```

Here F(y)=f*y and G(y)=g*y. Setting nonlinear=true adds (y1*y2/8,-y1²/16) to F; the ROS Jacobian includes this derivative. The other method names are DOPRI5 and RODAS5P. Caller matrices, y0, and h can be varied. The stage algebra is general in the derivation; the new native one-step example has two state components. Historical native solvers keep their original problem interfaces. COEFFICIENTS.json also includes compiled dense weights and directed raw-to-K allowances.
