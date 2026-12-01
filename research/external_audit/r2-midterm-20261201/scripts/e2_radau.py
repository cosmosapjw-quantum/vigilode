"""E2: SciPy Radau reference (time integration independent of the project; face formula shared with the model). Args: nt np rtol out.npy"""
import sys, time, json
import numpy as np
from scipy.integrate import solve_ivp
sys.path.insert(0, __file__.rsplit('/', 1)[0])
from sphere_model import *
nt, np_, rtol, out = int(sys.argv[1]), int(sys.argv[2]), float(sys.argv[3]), sys.argv[4]
M = faces(nt, np_); u0 = y0(nt, np_)
t = time.process_time()
s = solve_ivp(lambda t, u: rhs(M, t, u), (0, .2), u0, method='Radau', rtol=rtol, atol=1e-3 * rtol, jac=lambda t, u: jac(M, u)[0], t_eval=[.2])
assert s.success and s.t[-1] == .2
np.save(out, s.y[:, -1])
print(json.dumps({"nt": nt, "np": np_, "rtol": rtol, "nfev": s.nfev, "njev": s.njev, "nlu": s.nlu, "cpu_s": time.process_time() - t, "max": float(s.y[:, -1].max()), "min": float(s.y[:, -1].min())}))
