#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
SRC_DIR="${SCRIPT_DIR}/src"
BUILD_DIR="${SCRIPT_DIR}/build"

mkdir -p "${BUILD_DIR}"

CFLAGS="-O3 -march=native -fno-fast-math -ffp-contract=off -Wall -Wextra -I/usr/include/suitesparse"

echo "[c_runner/build.sh] Compiling libmalloc_counter.so ..."
gcc ${CFLAGS} -shared -fPIC \
    "${SRC_DIR}/malloc_counter_preload.c" \
    -o "${BUILD_DIR}/libmalloc_counter.so" \
    -ldl

echo "[c_runner/build.sh] Compiling c_sundials_bench ..."
gcc ${CFLAGS} \
    "${SRC_DIR}/json_loader.c" \
    "${SRC_DIR}/problems.c" \
    "${SRC_DIR}/solvers.c" \
    "${SRC_DIR}/main.c" \
    -o "${BUILD_DIR}/c_sundials_bench" \
    -lsundials_cvode \
    -lsundials_arkode \
    -lsundials_ida \
    -lsundials_nvecserial \
    -lsundials_sunmatrixdense \
    -lsundials_sunmatrixband \
    -lsundials_sunmatrixsparse \
    -lsundials_sunlinsoldense \
    -lsundials_sunlinsolband \
    -lsundials_sunlinsolklu \
    -lsundials_sunlinsolspgmr \
    -lsundials_sunlinsolspbcgs \
    -lsundials_sunnonlinsolfixedpoint \
    -lklu \
    -lfftw3 \
    -lm \
    -ldl

echo "[c_runner/build.sh] Built:"
ls -lh "${BUILD_DIR}/c_sundials_bench" "${BUILD_DIR}/libmalloc_counter.so"
