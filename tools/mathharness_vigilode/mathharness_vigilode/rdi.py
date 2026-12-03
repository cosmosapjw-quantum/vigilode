"""H1 ARK stage/coupling/output mutation replay, scoped to the frozen H0 controls."""
from copy import deepcopy
from fractions import Fraction as Q
import json
from pathlib import Path
import subprocess

from .evidence import identity, sha_file
from .exact import imex_tableau, imex_rational, screen_imex_ark

# E=F and L=G preserve the H0 ordering of the noncommuting pair.
E_H0 = ((-2, 1), (0, -3))
L_H0 = ((0, -1), (2, 0))
MINUS_I = ((-1, 0), (0, -1))
FIXTURE = Path("tools/mathharness_vigilode/fixtures/ark4_3_6l2sa_imex.json")
H0 = Path("research/vigilode_rdi/H0")


def edit(field, row, units, column=None):
    return {"field": field, "row": row, "column": column, "units": units}


SINGLES = {
    "color-balanced": [edit("a_exp", 3, 1, 0), edit("a_exp", 3, -1, 1),
                       edit("a_imp", 3, -1, 0), edit("a_imp", 3, 1, 1)],
    "embedded": [edit("b_hat", 0, 1), edit("b_hat", 1, -1)],
    "dense-interior": [edit("dense_d1", 0, 1), edit("dense_d2", 0, -1)],
}


def changed(tableau, edits):
    result = deepcopy(tableau)
    for op in edits:
        i, j = op["row"], op["column"]
        row = result[op["field"]] if j is None else result[op["field"]][i]
        idx = i if j is None else j
        row[idx] = str(imex_rational(row[idx]) + Q(op["units"], 64))
    return result


def matvec(m, v):
    return tuple(a*v[0] + b*v[1] for a, b in m)


def shifted(scale, l, rhs):
    a, b = 1 - scale*l[0][0], -scale*l[0][1]
    c, d = -scale*l[1][0], 1 - scale*l[1][1]
    det = a*d - b*c
    if not det:
        raise ValueError("singular linear stage")
    return ((d*rhs[0]-b*rhs[1])/det, (a*rhs[1]-c*rhs[0])/det)


def response(tableau, explicit, linear):
    t = imex_tableau(tableau)
    y, h = (Q(1), Q(2)), Q(1, 8)
    stages, e, l = [], [], []
    for i in range(t["stages"]):
        rhs = tuple(y[k] + h*sum(t["a_exp"][i][j]*e[j][k] + t["a_imp"][i][j]*l[j][k]
                                 for j in range(i)) for k in range(2))
        stage = shifted(h*t["a_imp"][i][i], linear, rhs)
        stages.append(stage)
        e.append(matvec(explicit, stage))
        l.append(matvec(linear, stage))

    def output(weights):
        return tuple(y[k] + h*sum(w*(u[k]+v[k]) for w, u, v in zip(weights, e, l))
                     for k in range(2))

    def dense(theta):
        return output([theta*(a + theta*(b + theta*c))
                       for a, b, c in zip(t["dense_d1"], t["dense_d2"], t["dense_d3"])])

    return {"stages": sum(stages, ()), "main": output(t["b"]), "embedded": output(t["b_hat"]),
            "dense_end": dense(Q(1)), "dense_half": dense(Q(1, 2))}


def witness(base, current):
    deltas = {k: max(abs(x-y) for x, y in zip(base[k], current[k])) for k in base}
    return {k: {"detected": bool(v), "max_abs_change": float(v)} for k, v in deltas.items()}


def context(root):
    # H0 assets are identified at the original project commit. Refuse stale bytes.
    manifest = json.loads((root/H0/"ARTIFACT_MANIFEST.json").read_text())
    names = ["ANALYSIS", "BASELINE_LOCK", "REFERENCES", "ASSET_MAP", "DENSE_HISTORICAL"]
    hashes, data = {}, {}
    for name in names:
        path = H0/(name + ".json")
        digest = sha_file(root/path)
        if digest != manifest[str(path)]["sha256"]:
            raise ValueError("changed H0 evidence: " + str(path))
        data[name] = json.loads((root/path).read_text())
        hashes[name] = digest
    a = data["ANALYSIS"]
    ark = [r for r in a["rows"] if r["arm"] == "ros_imex_ark43" and r["success"]]
    cases = data["REFERENCES"]["cases"]
    return {
        "sha256": hashes, "native_calls": a["new_native_calls"],
        "strict_matches": sum(x["strict"] is not None for x in a["comparisons"]),
        "strict_total": len(a["comparisons"]), "above_dense_target": data["DENSE_HISTORICAL"]["above_target"],
        "historical_dense_rows": len(data["DENSE_HISTORICAL"]["rows"]),
        "ark_pilot_rows": len(ark),
        "pilot_dense_exceeds_endpoint": sum(r["dense_error"] > r["endpoint_error"] for r in ark),
        "peak_ark_accepted_steps": max(r["accepted"] for r in ark),
        "reference_proxies": {k: v["proxy"] for k, v in cases.items()},
        "native_verifier": data["ASSET_MAP"]["frg_imex_algebra"]["source"],
    }


def audit(root, binary=None):
    root = Path(root)
    source = context(root)
    selected = ["color-balanced"]
    if source["peak_ark_accepted_steps"] > 1:
        selected.append("embedded")
    if source["pilot_dense_exceeds_endpoint"] or source["above_dense_target"]:
        selected.append("dense-interior")
    tableau = json.loads((root/FIXTURE).read_text())
    reduced_ref = response(tableau, MINUS_I, MINUS_I)
    full_ref = response(tableau, E_H0, L_H0)
    entries = []
    native_inputs = []

    def trial(name, edits, round_id):
        modified = changed(tableau, edits)
        rid = identity({"base": identity(tableau), "edits": edits})
        reduced = witness(reduced_ref, response(modified, MINUS_I, MINUS_I))
        full = witness(full_ref, response(modified, E_H0, L_H0))
        inherited = screen_imex_ark(modified)
        verdict = inherited["passes_order4_l_stable"]
        entries.append({
            "name": name, "round": round_id, "recipe_id": rid, "edits": edits,
            "equal_scalar_main_detected": reduced["main"]["detected"],
            "noncommuting_witnesses": full,
            "full_probe_detected": any(w["detected"] for w in full.values()),
            "stiff_endpoint_limits_exact": inherited["stiff_endpoint_limits_exact"],
            "b_blowup_coeff": inherited["b_blowup_coeff"],
            "b_hat_blowup_coeff": inherited["b_hat_blowup_coeff"],
            "dense_finite_stiff_limit_all_theta_exact": inherited["dense_output"]["finite_stiff_limit_all_theta_exact"],
            "inherited_screen_pass": verdict,
            "tree_main_max": inherited["max_order4_tree_err"],
            "tree_embedded_max": inherited["max_embedded_order3_err"],
            "tree_dense_max": inherited["dense_output"]["max_dense_order3_err"],
        })
        native_inputs.append({"recipe_id": rid, "edits": edits})

    trial("baseline", [], 0)
    for name in selected:
        trial(name, SINGLES[name], 1)
    # Second round explicitly composes only first-round blind spots of the
    # ablated scalar/main projection. Survival here is not an admission.
    blind = [r for r in entries if r["round"] == 1 and not r["equal_scalar_main_detected"]]
    if len(blind) >= 2:
        trial("compose-blind-spots", [op for r in blind for op in r["edits"]], 2)
    native = None
    if binary is not None:
        binary = Path(binary).resolve()
        proc = subprocess.run([str(binary), "--mutation-screen"], input=json.dumps(native_inputs),
                              capture_output=True, text=True, check=True, timeout=120)
        native = json.loads(proc.stdout)
        results = native["interval_reports"]
        if [r["recipe_id"] for r in results] != [r["recipe_id"] for r in entries]:
            raise ValueError("native receipt does not match ordered mutation batch")
        for saved, actual in zip(entries, results):
            if actual["status"] == "verifier_error":
                # The pre-existing native verifier calls Interval::new(-inf,inf)
                # when a stiff-limit leading term exceeds 1e-10. Its interval
                # type admits finite endpoints only. Preserve the failed call.
                unbounded = max(abs(Q(saved[k])) for k in ("b_blowup_coeff", "b_hat_blowup_coeff"))
                if unbounded > Q(1, 10**10) and "[-inf, inf]" in actual["error"]:
                    actual["exact_stiff_blowup_classified"] = True
                    continue
                raise ValueError("unexplained native verifier error: " + actual["error"])
            if actual["status"] != "finite_report" or saved["inherited_screen_pass"] != actual["passes"]:
                raise ValueError("native interval and inherited screen disagree: " + saved["name"])
        native["binary_sha256"] = sha_file(binary)
    return {"protocol": "H1-ARK-stage-mutation/1", "mathharness_base": "0.2.0", "H0": source,
            "tableau_sha256": sha_file(root/FIXTURE),
            "coefficient_semantics": {"python": "published rational strings plus exact binary64 dense weights",
                                      "native": "compiled binary64 tableau with dyadic edits and outward intervals"}, "delta": "1/64", "h": "1/8", "y": [1, 2],
            "E": E_H0, "L": L_H0, "probe_time": "1/2",
            "eliminated_by_full_probes": [r["name"] for r in entries if r["full_probe_detected"]],
            "survivors_under_scalar_main": [r["name"] for r in entries
                                             if r["round"] and not r["equal_scalar_main_detected"]],
            "second_round_parents": [r["recipe_id"] for r in blind], "recipes": entries,
            "native_directed_interval": native, "holdout_executions": 0,
            "performance_training_updates": 0, "native_solver_candidates_added": 0}
