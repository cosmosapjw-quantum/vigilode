#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
EXT_DIR="${EXT_DIR:-/tmp/imex_adversarial_ext}"
DEPS_DIR="${EXT_DIR}/fortran_deps"
BUILD_DIR="${EXT_DIR}/fortran_build"
OUT_BIN="${EXT_DIR}/fortran_imex_bench"

mkdir -p "${DEPS_DIR}" "${BUILD_DIR}"

# Expected upstream SHA256 checksums for reproducible non-vendored third-party Fortran sources
SHA_SUNDIALS_FDEB="89d25cb307970ef55b6689eaff3eb2e6069f3abdc96cb1a0ad793d35a90eb28e"
SHA_IRKC="725a827ab1ab25ae84c99c2fb5a1a4d1f9bad0d08d66805f8565bd7e4c297e7d"
SHA_PIROCK_ZIP="a080d60b7e9139767a0d91caa75f3f0407bf2f10e0f1ed7830f3d067f60505c8"
SHA_RODAS="d6caa9f2ac734d71ae3798ad4f73bc8d72ce3486c2b4cfc75d9b0c9986f5e602"
SHA_DCLAPACK="7bc629c0df1d627afa19829c61aa1ee7d7ac08a07b277cd0dd894b6b726ceeb9"

verify_sha() {
  local file="$1"
  local expected="$2"
  local got
  got="$(sha256sum "$file" | awk '{print $1}')"
  if [[ "$got" != "$expected" ]]; then
    echo "FATAL: SHA256 mismatch for $file (expected $expected, got $got)" >&2
    exit 2
  fi
}

# 1. SUNDIALS Fortran 2003 module interfaces (.mod) — version-pinned & SHA256-verified before extract
MOD_DIR="${DEPS_DIR}/sundials_deb/usr/include/sundials/fortran"
if [[ ! -f "${MOD_DIR}/farkode_arkstep_mod.mod" ]]; then
  echo "[fortran_build] Downloading libsundials-fortran-dev=6.4.1+dfsg1-3build4 (.deb)..."
  (
    cd "${DEPS_DIR}"
    apt-get download "libsundials-fortran-dev=6.4.1+dfsg1-3build4" >/dev/null
    DEB_FILE="$(ls -1 libsundials-fortran-dev_6.4.1+dfsg1-3build4_*.deb | head -n 1)"
    verify_sha "${DEB_FILE}" "${SHA_SUNDIALS_FDEB}"
    mkdir -p sundials_deb
    dpkg-deb -x "${DEB_FILE}" sundials_deb
  )
fi

# 2. Netlib IRKC (Shampine, Sommeijer, Verwer 2006)
if [[ ! -f "${DEPS_DIR}/irkc.f90" ]]; then
  echo "[fortran_build] Downloading Netlib irkc.f90..."
  curl -fsSL "https://www.netlib.org/ode/irkc.f90" -o "${DEPS_DIR}/irkc.f90"
fi
verify_sha "${DEPS_DIR}/irkc.f90" "${SHA_IRKC}"

# 3. Abdulle & Vilmart PIROCK (Yareta UNIGE archive)
if [[ ! -f "${DEPS_DIR}/pirock.zip" ]]; then
  echo "[fortran_build] Downloading PIROCK from Yareta UNIGE..."
  curl -fsSL "https://access.yareta.unige.ch/access/metadata/3568b2ed-243f-4595-88e8-906967559eff/download" \
    -o "${DEPS_DIR}/pirock.zip"
fi
verify_sha "${DEPS_DIR}/pirock.zip" "${SHA_PIROCK_ZIP}"
if [[ ! -f "${DEPS_DIR}/pirock_src/researchdata/pirock.f" ]]; then
  mkdir -p "${DEPS_DIR}/pirock_src"
  unzip -qo "${DEPS_DIR}/pirock.zip" -d "${DEPS_DIR}/pirock_src"
fi

# 4. Hairer & Wanner RODAS + dc_lapack (verbatim upstream via ODEInterface.jl mirror)
if [[ ! -f "${DEPS_DIR}/rodas.f" ]]; then
  echo "[fortran_build] Downloading Hairer RODAS..."
  curl -fsSL "https://raw.githubusercontent.com/luchr/ODEInterface.jl/master/src/rodas.f" -o "${DEPS_DIR}/rodas.f"
fi
verify_sha "${DEPS_DIR}/rodas.f" "${SHA_RODAS}"

if [[ ! -f "${DEPS_DIR}/dc_lapack.f" ]]; then
  echo "[fortran_build] Downloading Hairer dc_lapack.f..."
  curl -fsSL "https://raw.githubusercontent.com/luchr/ODEInterface.jl/master/src/dc_lapack.f" -o "${DEPS_DIR}/dc_lapack.f"
fi
verify_sha "${DEPS_DIR}/dc_lapack.f" "${SHA_DCLAPACK}"

# Record SHA256 ledger for ENVIRONMENT_LOCK.json
(
  cd "${DEPS_DIR}"
  sha256sum irkc.f90 pirock.zip pirock_src/researchdata/pirock.f pirock_src/researchdata/decsol.f rodas.f dc_lapack.f \
    > "${DEPS_DIR}/FORTRAN_DEPS_SHA256SUMS"
  if ls libsundials-fortran-dev_*.deb >/dev/null 2>&1; then
    sha256sum libsundials-fortran-dev_*.deb >> "${DEPS_DIR}/FORTRAN_DEPS_SHA256SUMS"
  fi
)

# Build libmalloc_counter.so if missing
if [[ ! -f "${EXT_DIR}/libmalloc_counter.so" ]]; then
  gcc -O3 -shared -fPIC "${SCRIPT_DIR}/malloc_counter_preload.c" -o "${EXT_DIR}/libmalloc_counter.so" -ldl
fi

echo "[fortran_build] Compiling third-party Fortran solver libraries (-O3 -march=native -fstack-arrays)..."
gfortran -O3 -march=native -fstack-arrays -J"${BUILD_DIR}" -c "${DEPS_DIR}/irkc.f90" -o "${BUILD_DIR}/irkc.o"
gfortran -O3 -march=native -fstack-arrays -std=legacy -fallow-argument-mismatch \
  -I"${DEPS_DIR}/pirock_src/researchdata" \
  -c "${DEPS_DIR}/pirock_src/researchdata/pirock.f" -o "${BUILD_DIR}/pirock.o"
gfortran -O3 -march=native -fstack-arrays -std=legacy \
  -c "${DEPS_DIR}/pirock_src/researchdata/decsol.f" -o "${BUILD_DIR}/decsol.o"
gfortran -O3 -march=native -fstack-arrays -std=legacy -fallow-argument-mismatch \
  -c "${DEPS_DIR}/rodas.f" -o "${BUILD_DIR}/rodas.o"
gfortran -O3 -march=native -fstack-arrays -std=legacy \
  -c "${DEPS_DIR}/dc_lapack.f" -o "${BUILD_DIR}/dc_lapack.o"

echo "[fortran_build] Compiling C FARKode bridge & Fortran benchmark harness..."
gcc -O3 -march=native -Wall -Wextra -c "${SCRIPT_DIR}/farkode_linsol_bridge.c" -o "${BUILD_DIR}/farkode_linsol_bridge.o"

gfortran -O3 -march=native -fstack-arrays -Wall -Wno-unused-dummy-argument \
  -I"${MOD_DIR}" -I"${BUILD_DIR}" -J"${BUILD_DIR}" \
  -c "${SCRIPT_DIR}/fortran_imex_cases.f90" -o "${BUILD_DIR}/fortran_imex_cases.o"

gfortran -O3 -march=native -fstack-arrays -Wall -Wno-unused-dummy-argument \
  -I"${MOD_DIR}" -I"${BUILD_DIR}" -J"${BUILD_DIR}" \
  -c "${SCRIPT_DIR}/fortran_imex_bench.f90" -o "${BUILD_DIR}/fortran_imex_bench.o"

echo "[fortran_build] Linking ${OUT_BIN}..."
gfortran -O3 -march=native \
  "${BUILD_DIR}/fortran_imex_bench.o" \
  "${BUILD_DIR}/fortran_imex_cases.o" \
  "${BUILD_DIR}/farkode_linsol_bridge.o" \
  "${BUILD_DIR}/irkc.o" \
  "${BUILD_DIR}/pirock.o" \
  "${BUILD_DIR}/decsol.o" \
  "${BUILD_DIR}/rodas.o" \
  "${BUILD_DIR}/dc_lapack.o" \
  -o "${OUT_BIN}" \
  -lsundials_farkode_mod -lsundials_arkode \
  -lsundials_fnvecserial_mod -lsundials_nvecserial \
  -lsundials_fsunmatrixsparse_mod -lsundials_sunmatrixsparse \
  -lsundials_fsunlinsolklu_mod -lsundials_sunlinsolklu \
  -lsundials_fsunlinsolspgmr_mod -lsundials_sunlinsolspgmr \
  -lklu -lfftw3 -llapack -lblas -ldl -lm

echo "[fortran_build] Built ${OUT_BIN} successfully."
