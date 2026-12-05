"""Finite, independent explanations of frozen native B4 failures; not native tests."""
from pathlib import Path
import json
import math
import numpy as np

ROOT = Path(__file__).resolve().parent
ORIGINAL = json.loads((ROOT / 'original_observations.json').read_text())
BY_TEST = {r['test']: r['data'] for r in ORIGINAL['records']}
ABS_MATCH = 2.0e-11

def orders(errors):
    return [math.log2(a / b) for a, b in zip(errors, errors[1:])]

def compare(errors, original):
    discrepancy = max(abs(a - b) for a, b in zip(errors, original))
    assert len(errors) == len(original)
    assert discrepancy <= ABS_MATCH, (errors, original, discrepancy)
    return discrepancy

def sphere():
    rows = []
    for name in ['Y10', 'Y20']:
        native = next(r for r in BY_TEST['c2_sphere_convergence']['rows'] if r['mode'] == name)
        sampled, continuous, first_theta = [], [], []
        for n in [16, 32, 64, 128]:
            d = math.pi / n
            theta = (np.arange(n) + 0.5) * d
            band = (theta >= math.pi / 6) & (theta <= 5 * math.pi / 6)
            z = np.cos(theta)
            sinc = math.sin(d) / d
            if name == 'Y10':
                sampled.append(float((1 - sinc) * np.max(np.abs(z[band])) / np.max(np.abs(z))))
                continuous.append((1 - sinc) * math.cos(math.pi / 6))
            else:
                a = 1.5 * sinc * (1 + math.cos(d)) - 3
                b = 9 - 3 * sinc * (1 + 2 * math.cos(d))
                sampled.append(float(np.max(np.abs(a + b * z[band] ** 2)) / (6 * np.max(np.abs(1.5 * z ** 2 - 0.5)))))
                continuous.append(max(abs(a), abs(a + 0.75 * b)) / 6)
            first_theta.append(float(theta[band][0] * 180 / math.pi))
        rows.append({'mode': name, 'sampled_errors': sampled, 'sampled_orders': orders(sampled),
                     'native_error_max_discrepancy': compare(sampled, native['band_errors']),
                     'continuous_band_errors_diagnostic_only': continuous,
                     'continuous_band_orders_diagnostic_only': orders(continuous),
                     'first_sample_colatitude_degrees': first_theta})
    return rows

def product_field(n, lengths, phase):
    dims = len(lengths)
    factors, second = [], []
    for axis, length in enumerate(lengths):
        x = (np.arange(n) + 0.5) * (length / n)
        angle = 2 * math.pi * x / length + phase
        s, c = np.sin(angle), np.cos(angle)
        shape = [1] * dims
        shape[axis] = n
        f = np.exp(s).reshape(shape)
        factors.append(f)
        second.append((2 * math.pi / length) ** 2 * (c * c - s).reshape(shape) * f)
    value = np.ones([n] * dims)
    for f in factors:
        value *= f
    lap = np.zeros_like(value)
    for axis in range(dims):
        term = np.broadcast_to(second[axis], value.shape).copy()
        for other in range(dims):
            if other != axis:
                term *= factors[other]
        lap += term
    return value, lap

def periodic_lap(u, lengths):
    out = np.zeros_like(u)
    for axis, length in enumerate(lengths):
        h = length / u.shape[axis]
        out += (np.roll(u, 1, axis) - 2 * u + np.roll(u, -1, axis)) / h ** 2
    return out

def reaction():
    rows = []
    for native in BY_TEST['c7_reaction_truncation']['rows']:
        model, dims = native['model'], native['dims']
        lengths = [1.0, 2.0, 0.5][:dims]
        errors = []
        for n in native['ladder']:
            a, la = product_field(n, lengths, 0.0)
            b, lb = product_field(n, lengths, 1.0)
            u, v, lu, lv = 0.3 * a, 0.2 * b, 0.3 * la, 0.2 * lb
            du, dv = periodic_lap(u, lengths), periodic_lap(v, lengths)
            if model == 'GrayScott':
                r1, r2 = -u * v * v + 0.04 * (1 - u), u * v * v - 0.1 * v
                exact = [0.002 * lu + r1, 0.001 * lv + r2]
                discrete = [0.002 * du + r1, 0.001 * dv + r2]
            elif model == 'Brusselator':
                r1, r2 = 1 + u * u * v - 4.4 * u, 3.4 * u - u * u * v
                exact = [r1 + 0.002 * lu, r2 + 0.004 * lv]
                discrete = [r1 + 0.002 * du, r2 + 0.004 * dv]
            elif model == 'SineGordon':
                exact = [v, 0.5 * lu - np.sin(u)]
                discrete = [v, 0.5 * du - np.sin(u)]
            else:
                y = 0.5 * a - 0.6
                exact = [0.005 * la + y - y * y * y]
                discrete = [0.01 * periodic_lap(y, lengths) + y - y * y * y]
            errors.append(float(max(np.max(np.abs(d - e)) for d, e in zip(discrete, exact)) /
                                max(np.max(np.abs(e)) for e in exact)))
        rows.append({'model': model, 'dimensions': dims, 'errors': errors, 'orders': orders(errors),
                     'native_error_max_discrepancy': compare(errors, native['errors'])})
    return rows

def periodic_helmholtz():
    native = next(r for r in BY_TEST['c1_cartesian_helmholtz_convergence']['rows']
                  if r['case'] == '3D' and r['boundaries'] == ['P', 'P', 'P'])
    errors = []
    residuals = []
    for n in [8, 16, 32]:
        u, lap = product_field(n, [1.0] * 3, 0.0)
        rhs = u - lap
        eigen = -4 * n ** 2 * np.sin(math.pi * np.arange(n) / n) ** 2
        symbol = 1 - eigen[:, None, None] - eigen[None, :, None] - eigen[None, None, :]
        solution = np.fft.ifftn(np.fft.fftn(rhs) / symbol).real
        errors.append(float(np.max(np.abs(solution - u)) / np.max(np.abs(u))))
        residuals.append(float(np.linalg.norm(solution - periodic_lap(solution, [1.0] * 3) - rhs) /
                               np.linalg.norm(rhs)))
    return {'method': 'independent FFT diagonalization; native used conjugate gradients',
            'grids': [8, 16, 32], 'errors': errors, 'orders': orders(errors), 'true_relative_residuals': residuals,
            'native_error_max_discrepancy': compare(errors, native['errors'])}

def main():
    result = {'claim': 'fixed discrete definitions reproduce frozen numerical failures',
              'native_execution_performed': False, 'native_source_changed': False,
              'frozen_gate_reclassified': False, 'absolute_agreement_bound': ABS_MATCH,
              'sphere': sphere(), 'reaction': reaction(), 'cartesian_3d_periodic': periodic_helmholtz(),
              'limitations': ['not a proof of convergence for all inputs or grids',
                              'does not execute or repair native Rust code',
                              'continuous-band diagnostic is not substituted for the frozen sampled-band gate',
                              'anisotropic Cartesian case not independently recomputed here']}
    target = ROOT / 'run_001' / 'result.json'
    target.write_text(json.dumps(result, indent=2) + '\n')
    print(json.dumps(result, indent=2))

if __name__ == '__main__':
    main()
