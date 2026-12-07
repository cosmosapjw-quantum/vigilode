#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
BUILD_DIR="$SCRIPT_DIR/build"
mkdir -p "$BUILD_DIR"

REPO_ROOT="$(cd "$SCRIPT_DIR/../../.." && pwd)"
NETLIB_DIR="${NETLIB_DIR:-$REPO_ROOT/crates/vigilode-bench/native/netlib}"
HAIRER_DIR="${HAIRER_DIR:-$REPO_ROOT/crates/vigilode-bench/native/hairer}"
FDEPS_DIR="${FDEPS_DIR:-${VIGILODE_ADV_PRESERVED_DIR:-/home/cosmosapjw/vigilode-preserved/20261206-adversarial-bench}/ext_env/fortran_deps}"
PIROCK_DIR="$FDEPS_DIR/pirock_src/researchdata"

CFLAGS=(-O3 -march=native -fno-fast-math -ffp-contract=off -Wall -Wextra)
FFLAGS_F77=(-O3 -march=native -fno-fast-math -ffp-contract=off -std=legacy -fallow-argument-mismatch)
FFLAGS_F90=(-O3 -march=native -fno-fast-math -ffp-contract=off -J"$BUILD_DIR" -I"$BUILD_DIR")

echo "[fortran_runner] Building C helpers and malloc_counter preload..."
gcc "${CFLAGS[@]}" -fPIC -shared -o "$BUILD_DIR/libmalloc_counter.so" "$SCRIPT_DIR/malloc_counter_preload.c" -ldl
gcc "${CFLAGS[@]}" -c "$SCRIPT_DIR/fortran_helpers.c" -o "$BUILD_DIR/fortran_helpers.o"

echo "[fortran_runner] Compiling shared Fortran case/operator module..."
gfortran "${FFLAGS_F90[@]}" -c "$SCRIPT_DIR/fortran_cases.f90" -o "$BUILD_DIR/fortran_cases.o"

echo "[fortran_runner] Building bin_parity..."
gfortran "${FFLAGS_F90[@]}" -c "$SCRIPT_DIR/driver_parity.f90" -o "$BUILD_DIR/driver_parity.o"
gfortran -O3 -march=native -fno-fast-math -ffp-contract=off \
  "$BUILD_DIR/driver_parity.o" \
  "$BUILD_DIR/fortran_cases.o" \
  "$BUILD_DIR/fortran_helpers.o" \
  -o "$BUILD_DIR/bin_parity" -ldl -lm

echo "[fortran_runner] Building bin_model_cost..."
gfortran "${FFLAGS_F90[@]}" -c "$SCRIPT_DIR/driver_model_cost.f90" -o "$BUILD_DIR/driver_model_cost.o"
gfortran -O3 -march=native -fno-fast-math -ffp-contract=off \
  "$BUILD_DIR/driver_model_cost.o" \
  "$BUILD_DIR/fortran_cases.o" \
  "$BUILD_DIR/fortran_helpers.o" \
  -o "$BUILD_DIR/bin_model_cost" -ldl -lm

echo "[fortran_runner] Building bin_dvode (Netlib DVODE + LINPACK + Reference BLAS1)..."
for src in vode dgefa dgesl dgbfa dgbsl; do
  gfortran "${FFLAGS_F77[@]}" -c "$NETLIB_DIR/${src}.f" -o "$BUILD_DIR/${src}.o"
done
gfortran "${FFLAGS_F77[@]}" -c "$SCRIPT_DIR/blas1_netlib.f" -o "$BUILD_DIR/blas1_netlib.o"
gfortran "${FFLAGS_F90[@]}" -c "$SCRIPT_DIR/driver_dvode.f90" -o "$BUILD_DIR/driver_dvode.o"
gfortran -O3 -march=native -fno-fast-math -ffp-contract=off \
  "$BUILD_DIR/driver_dvode.o" \
  "$BUILD_DIR/fortran_cases.o" \
  "$BUILD_DIR/fortran_helpers.o" \
  "$BUILD_DIR/vode.o" \
  "$BUILD_DIR/dgefa.o" \
  "$BUILD_DIR/dgesl.o" \
  "$BUILD_DIR/dgbfa.o" \
  "$BUILD_DIR/dgbsl.o" \
  "$BUILD_DIR/blas1_netlib.o" \
  -o "$BUILD_DIR/bin_dvode" -ldl -lm

echo "[fortran_runner] Building bin_radau5 (Hairer RADAU5)..."
gfortran "${FFLAGS_F77[@]}" -c "$HAIRER_DIR/radau_decsol.f" -o "$BUILD_DIR/radau_decsol.o"
gfortran "${FFLAGS_F90[@]}" -c "$SCRIPT_DIR/driver_radau5.f90" -o "$BUILD_DIR/driver_radau5.o"
gfortran -O3 -march=native -fno-fast-math -ffp-contract=off \
  "$BUILD_DIR/driver_radau5.o" \
  "$BUILD_DIR/fortran_cases.o" \
  "$BUILD_DIR/fortran_helpers.o" \
  "$BUILD_DIR/radau_decsol.o" \
  -o "$BUILD_DIR/bin_radau5" -ldl -lm

echo "[fortran_runner] Building bin_rodas (Hairer RODAS)..."
gfortran "${FFLAGS_F77[@]}" -c "$HAIRER_DIR/rodas_decsol.f" -o "$BUILD_DIR/rodas_decsol.o"
gfortran "${FFLAGS_F90[@]}" -c "$SCRIPT_DIR/driver_rodas.f90" -o "$BUILD_DIR/driver_rodas.o"
gfortran -O3 -march=native -fno-fast-math -ffp-contract=off \
  "$BUILD_DIR/driver_rodas.o" \
  "$BUILD_DIR/fortran_cases.o" \
  "$BUILD_DIR/fortran_helpers.o" \
  "$BUILD_DIR/rodas_decsol.o" \
  -o "$BUILD_DIR/bin_rodas" -ldl -lm

echo "[fortran_runner] Building bin_rkc (Netlib IRKC + Abdulle-Vilmart PIROCK)..."
gfortran "${FFLAGS_F90[@]}" -c "$FDEPS_DIR/irkc.f90" -o "$BUILD_DIR/irkc.o"
gfortran "${FFLAGS_F77[@]}" -I"$PIROCK_DIR" -c "$PIROCK_DIR/pirock.f" -o "$BUILD_DIR/pirock.o"
gfortran "${FFLAGS_F77[@]}" -c "$PIROCK_DIR/decsol.f" -o "$BUILD_DIR/pirock_decsol.o"
gfortran "${FFLAGS_F90[@]}" -c "$SCRIPT_DIR/driver_rkc.f90" -o "$BUILD_DIR/driver_rkc.o"
gfortran -O3 -march=native -fno-fast-math -ffp-contract=off \
  "$BUILD_DIR/driver_rkc.o" \
  "$BUILD_DIR/fortran_cases.o" \
  "$BUILD_DIR/fortran_helpers.o" \
  "$BUILD_DIR/irkc.o" \
  "$BUILD_DIR/pirock.o" \
  "$BUILD_DIR/pirock_decsol.o" \
  -o "$BUILD_DIR/bin_rkc" -ldl -lm

chmod +x "$SCRIPT_DIR/run_fortran.py"
echo "[fortran_runner] Build complete:"
ls -lh "$BUILD_DIR"/bin_* "$BUILD_DIR/libmalloc_counter.so"
