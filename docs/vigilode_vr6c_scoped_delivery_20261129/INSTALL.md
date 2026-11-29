# VigilODE 0.2.0 scoped endpoint RC2, offline delivery candidate

NOT a tagged/published release. Owner scope acceptance pending. Read
docs/RELEASE_REVIEW.md and docs/USER_CONTRACT.md before using the code.
In particular, original finite-ladder spatial convergence C1/C2/C7 failed
(1.7849483342823311, 1.489466984922203, 1.3328077123911466 vs 1.9).
This package concerns temporal integration of declared semidiscrete equations,
not universal PDE convergence or certified global error. Generic P1/custom MOL,
opaque JVP/FD, JVP8, dense/events/DAE and goal/certified outputs are excluded
from the qualified subset. Existing broader research symbols are not removed.
Original production and G0 remain HOLD.

## Requirements
Linux-like shell (tested Linux x86-64), Rust 1.94.1 already installed, a
compatible native compiler/linker, Python 3.12+ (tar extraction filter and
tomllib), and enough disk for the vendor and Cargo build output. The toolchain
itself is not bundled. No crates.io registry publish or download is needed
for the tested build with the bundled vendor. Other platforms untested.

## Verify and build
1. Compare the archive SHA256 with the separately supplied SHA256SUMS from the
   trusted research record. Extract the outer archive in a new directory.
2. From the extracted envelope directory (the directory with this INSTALL.md):

       python3 verify_delivery.py --extract-source build-input

   This verifies all bundled files, the original RC2 archive and each vendored
   package against Cargo.lock, then extracts only the authenticated source
   archive to the new build-input directory.
3. Keep the outer directory intact so the mandatory review remains with the
   source. Build from the extracted source, using the bundled vendor:

       VENDOR="$(pwd)/vendor"
       cd build-input/vigilode-scoped
       bash tools/cargo-offline.sh --vendor-dir "$VENDOR" run --frozen --profile measurement -p vigilode --example scoped_endpoint_quickstart

   The quickstart checks explicit, supplied band direct, and Fourier routes.
   Success is SCOPED_ENDPOINT_QUICKSTART_OK.
4. Optional extracted-package contract test (not full production CI):

       bash tools/cargo-offline.sh --vendor-dir "$VENDOR" test --frozen --profile measurement -p vigilode --test scoped_release_qualification --test release_endpoint_contracts --test release_mol_contracts --test low_rank_endpoint_contracts --test release_sparse_jvp_failure --test release_time_aware -- --test-threads=1

Inspect success and final time on all native outcomes before using endpoint
states. Failure may carry accepted partial state and work, but unclassified
native Err can lack a receipt. Do not replay arbitrary stateful callbacks.
No default changes, no new performance claim.

Source provenance: tested RC2 commit 2f29808fcdf22b73e3fc14911d71008ee677812e;
review authority 21552ae2fc7af8af24a66b524e7862ebebdeb3f6.
Cargo documentation: https://doc.rust-lang.org/cargo/commands/cargo-vendor.html
and https://doc.rust-lang.org/cargo/reference/source-replacement.html .
