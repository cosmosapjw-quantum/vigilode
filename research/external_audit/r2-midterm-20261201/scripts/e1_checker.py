"""E1: is N06's source check limit attainable? Compare matrix action, face-flux action and 50-digit reference with the native callbacks stored by N06."""
import json, sys, numpy as np, mpmath as mp, math
sys.path.insert(0, __file__.rsplit('/', 1)[0])
from sphere_model import *
import os as _os; AUDIT_ROOT = _os.environ.get("AUDIT_REPO_ROOT") or _os.path.abspath(_os.path.join(_os.path.dirname(_os.path.abspath(__file__)), "../../../.."))
mp.mp.dps = 50
R2 = AUDIT_ROOT + "/research/vigilode_r2/R2-N06/campaign01"
out = {}
for nt, np_ in ((64, 128), (96, 192)):
    s = json.load(open(f"{R2}/source_candidate_{nt}.stdout")); M = faces(nt, np_)
    yv = np.array(s['y0']); areaN = np.array(s['area'])
    r = {}
    r['area_rel_diff_vs_native'] = float(np.max(np.abs(areaN / M['area'] - 1)))
    r['y0_maxdiff_vs_native_formula'] = float(np.max(np.abs(yv - y0(nt, np_))))
    M['area'] = areaN   # use native area from here on
    J, A = jac(M, yv)
    rmax = float(np.max(np.abs(np.array(s['rhs'])))); r['rhs_scale_max'] = rmax
    # 50-digit exact action of the same face formula with exactly the f64 inputs (g, area, v) used by both codes
    mg = [mp.mpf(float(x)) for x in M['g']]; ma = [mp.mpf(float(x)) for x in areaN]
    I, Jn = M['i'], M['j']
    def exact_flux(v):
        o = [mp.mpf(0)] * M['n']; mv = [mp.mpf(float(x)) for x in v]
        for k in range(len(mg)):
            z = mg[k] * (mv[I[k]] - mv[Jn[k]])
            o[I[k]] -= z / ma[I[k]]; o[Jn[k]] += z / ma[Jn[k]]
        return o
    def cmpv(tag, native, v, nonlin):
        ex = exact_flux(v); n = M['n']
        ref = np.array([float(ex[k]) for k in range(n)]) + nonlin
        mat = (A @ v) + nonlin; fl = flux(M, v) + nonlin
        scale = np.abs(A) @ np.abs(v) + np.abs(nonlin)        # componentwise |A||v|
        den = max(1.0, float(np.max(np.abs(native))))
        q = {'native_vs_flux_rel': float(np.max(np.abs(fl - native)) / den), 'native_vs_matrix_rel': float(np.max(np.abs(mat - native)) / den),
             'matrix_vs_exact_abs_max': float(np.max(np.abs(mat - ref))), 'flux_vs_exact_abs_max': float(np.max(np.abs(fl - ref))),
             'native_vs_exact_abs_max': float(np.max(np.abs(np.array(native) - ref))),
             'matrix_error_over_absAabsv_max': float(np.max(np.abs(mat - ref) / np.maximum(scale, 1e-300))),
             'matrix_error_over_absAabsv_max_in_eps': float(np.max(np.abs(mat - ref) / np.maximum(scale, 1e-300)) / np.finfo(float).eps),
             'absAabsv_max': float(scale.max()), 'matrix_relative_error_vs_den': float(np.max(np.abs(mat - ref)) / den),
             'attainable_floor_eps_absAabsv_over_den': float(np.finfo(float).eps * scale.max() / den)}
        return q
    r['rhs_check'] = cmpv('rhs', np.array(s['rhs']), yv, 1.5 * yv * (1 - yv))
    r['jvp_checks'] = []
    for v, nat in zip(s['directions'], s['jvps']):
        v = np.array(v); r['jvp_checks'].append(cmpv('jvp', np.array(nat), v, 1.5 * (1 - 2 * yv) * v))
    # original checker limits: rhs 5e-10, jvp 5e-12 (max over directions), relative to max(1, max|native|)
    r['original_limits'] = {'rhs_rel': 5e-10, 'jvp_rel_max': 5e-12}
    r['jvp_direction0_is_constant'] = bool(np.all(np.array(s['directions'][0]) == 1.0))
    # positive control: perturb one face coefficient by 1e-9 relative and see which check sees it
    Mp = dict(M); Mp['g'] = M['g'].copy(); k = int(np.argmax(Mp['g'])); Mp['g'][k] *= (1 + 1e-9)
    d = np.array(s['jvps'][0])
    v0 = np.array(s['directions'][0])
    v1 = np.array(s['directions'][1])
    r['positive_control_flux_rel_change_dir1'] = float(np.max(np.abs(flux(Mp, v1) - flux(M, v1))) / max(1., np.max(np.abs(np.array(s['jvps'][1])))))
    Jm, Am = jac(Mp, yv)
    r['positive_control_matrix_rel_change_dir1'] = float(np.max(np.abs(Am @ v1 - A @ v1)) / max(1., np.max(np.abs(np.array(s['jvps'][1])))))
    out[f"{nt}x{np_}"] = r
json.dump(out, open(sys.argv[1], "w"), indent=1)
for k, r in out.items():
    print(k, 'area', r['area_rel_diff_vs_native'], 'y0', r['y0_maxdiff_vs_native_formula'], 'const dir', r['jvp_direction0_is_constant'])
    print('  rhs:', {a: ('%.3g' % b) for a, b in r['rhs_check'].items() if a in ('native_vs_matrix_rel', 'native_vs_flux_rel', 'matrix_vs_exact_abs_max', 'attainable_floor_eps_absAabsv_over_den', 'matrix_error_over_absAabsv_max_in_eps')})
    for idx, q in enumerate(r['jvp_checks']): print('  jvp', idx, {a: ('%.3g' % b) for a, b in q.items() if a in ('native_vs_matrix_rel', 'native_vs_flux_rel', 'matrix_vs_exact_abs_max', 'attainable_floor_eps_absAabsv_over_den')})
    print('  positive control flux/matrix rel change', r['positive_control_flux_rel_change_dir1'], r['positive_control_matrix_rel_change_dir1'])
