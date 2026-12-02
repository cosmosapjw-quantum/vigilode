#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
OUT_DIR="/tmp/imex_adversarial_ext"
mkdir -p "$OUT_DIR"

gcc -Wall -Wextra -O2 -shared -fPIC \
    "$SCRIPT_DIR/malloc_counter_preload.c" \
    -o "$OUT_DIR/libmalloc_counter.so" \
    -ldl

gcc -Wall -Wextra -O3 -march=native -DNDEBUG \
    -I/usr/include/suitesparse \
    "$SCRIPT_DIR/sundials_arkode_bench.c" \
    -o "$OUT_DIR/sundials_arkode_bench" \
    -lsundials_arkode \
    -lsundials_nvecserial \
    -lsundials_sunlinsolklu \
    -lsundials_sunlinsolspgmr \
    -lsundials_sunmatrixsparse \
    -lfftw3 \
    -lm \
    -ldl

echo "Built $OUT_DIR/libmalloc_counter.so and $OUT_DIR/sundials_arkode_bench successfully."
