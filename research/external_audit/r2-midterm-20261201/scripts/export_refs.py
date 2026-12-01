"""Write the stored E2 reference states: CVODE as little-endian float64 files cv_<nt>_1e-13.bin (input of e3_errors.py, e4_run.py, e4l_lowload.py, mf_default_run.py, rc2_declared_pattern)
and Radau as rd_<nt>_1e-12.npy (input of e3_errors.py).
Usage: export_refs.py <evidence/e2 dir> <out dir>"""
import numpy as np, os, sys
D, OUT = sys.argv[1:3]; os.makedirs(OUT, exist_ok=True)
for g, nt in (("64x128", 64), ("96x192", 96)):
    z = np.load(f"{D}/refs_{g}.npz"); key = [k for k in z.files if k.startswith("cvode") and "13" in k] or [k for k in z.files if "cv" in k]
    if not key: raise SystemExit(f"no CVODE reference key in {z.files}")
    z[key[0]].astype("<f8").tofile(f"{OUT}/cv_{nt}_1e-13.bin"); print(g, key[0], z[key[0]].shape)
    r = [k for k in z.files if k.startswith("radau")]; np.save(f"{OUT}/rd_{nt}_1e-12.npy", z[r[0]]); print(g, r[0], z[r[0]].shape)
