#!/usr/bin/env python3
"""CAPABILITY_MATRIX.json: curated capability units over the static module inventory.

A unit is a set of modules selected by a regular expression on the module path, with hand-written
fields: what it is, how it is reached today, what evidence exists, with which solver families it has
been run, which combinations were never tried, and what this run concluded. The aggregates (modules,
lines, reach, exercise, ledger verdicts) are computed from `results/MODULE_INVENTORY.json`; the
hand-written fields are statements of the audit and carry their basis.

Usage: build_capability_matrix.py <inventory.json> <out.json>
"""
import collections
import json
import re
import sys

# reach: default | facade-opt-in | registry | crate-only | isolated | stub
UNITS = [
 # ---------------------------------------------------------------- integrators
 dict(id="I1", name="RODAS5P protected drivers", pattern=r"rodas5p_fast\.rs|rodas5p_fast_dense|rodas5p_matrix_free_fast|dense_output_v2|rodas5p_fast_small\.rs",
      reach="default", families=["rodas5p"],
      evidence="Production. Default path golden tests; scoped rc2; direct routes within 1 to 2 times the best external solver in the mid-adversarial benchmark of 2026-11-29.",
      this_run="Unchanged. E3 (emulated): at matched error it needs 3 to 5 times fewer steps than BDF, about as many factorizations and 6 to 10 times more Jacobians."),
 dict(id="I2", name="DOPRI5 and the DOPRI5/RODAS5P switcher", pattern=r"dopri5|explicit|switch|hysteresis",
      reach="default", families=["dopri5", "switching"],
      evidence="Production for the explicit method; switcher adopted lineage of loop L1.", this_run="Unchanged."),
 dict(id="I3", name="Peer two-step W methods (PPSW1, PTSW2B)", pattern=r"ppsw1|ptsw2b|peer",
      reach="registry", families=["peer"],
      evidence="PPSW1 scoped calibration; step ratio against RODAS5P about 11 on its development cases; VR3-E mutations negative. PTSW2B is an order-2 control method, isolated.",
      this_run="Not run. Section 6.7 of THEORY.md applies to this family without change: a stale-step factor is an exact W-stage solve."),
 dict(id="I4", name="BDF1/2 and Radau IIA(3) reference implementations", pattern=r"(^|/)bdf|radau",
      reach="registry", families=["bdf", "radau"],
      evidence="Reference implementations only; bit-for-bit adapters.", this_run="Unchanged."),
 dict(id="I5", name="Exponential integrators (PEXPRB54s4, phi actions, Lawson)", pattern=r"exponential|pexprb|lawson|taylor_phi|phi",
      reach="registry", families=["exponential", "lawson"],
      evidence="PEXPRB: 0.136 of the accepted steps and 7 times fewer JVPs than the matrix-free policy P1, slower in time (893 to 2463 allocations per step at n 32 to 128).",
      this_run="Not run. Recycle proposal in NEGATIVE_RECYCLE.json (allocation-free phi kernel, large n)."),
 dict(id="I6", name="Lagged-LU RODAS5P (B1 family) with relaxations", pattern=r"rodas5p_lagged|resolvent_transport",
      reach="registry", families=["rodas5p"],
      evidence="B1c failed its count gate (L-0141).",
      this_run="Cayley relaxation fails the count gate (0.525, 0.561); transported preconditioner passes it (0.300, 0.193 with two terms). Wall time of every lagged arm 1.7 to 14 times the protected driver on every measured case. Reachable through MethodParams::lagged_relaxation."),
 dict(id="I7", name="Frozen W5 tables of VR3 (RADAU-13, GAUSS-13, D6-16, 58-stage witness)", pattern=r"vr3|w5_|wmethod|level_tableau",
      reach="docs-only", families=["w-method"],
      evidence="Offline constructions and coefficient tables under docs/vigilode_vr3b, vr3c, vr3d; no module in any crate. The VR3-D report evaluates them in the matrix-free exact-JVP regime (median speedup against P1 0.18 to 0.43).",
      this_run="Emulated: order 5 for any matrix confirmed; stiff order reduction on Robertson, HIRES, OREGO; competitive in steps on the 1D Brusselator. Frozen-Jacobian arms in E3, E4, E7."),
 # ------------------------------------------------------------ stage linear algebra
 dict(id="L1", name="Dense LU kernels (in place, column extents, faer)", pattern=r"lu_research|stage_clients/dense_lu\.rs|matrix\.rs|linear_solve",
      reach="default", families=["rodas5p", "bdf", "radau"],
      evidence="Protected.", this_run="K1: elimination is blocked; the stored-factor solve and the dense product are single running sums (about one sixth of the elimination's rate per operation)."),
 dict(id="L2", name="Banded kernels and banded stage clients (tight, two-way)", pattern=r"banded",
      reach="facade-opt-in", families=["rodas5p"],
      evidence="Tight is bit-identical to the protected kernel; two-way agrees to rounding.",
      this_run="Reachable through MethodParams::stages. UC-C5: 2.4 to 36 times slower than the sparse client on 2D grids with bandwidth 48 to 160, 13 to 33 times slower in 3D."),
 dict(id="L3", name="Matrix-free GMRES stage solves and the column-tested policies", pattern=r"stage_clients/krylov|gmres|lgmres|arnoldi",
      reach="default", families=["rodas5p"],
      evidence="Shipped route; the column-tested policies P1 and P2 are opt-in. The mid-adversarial report of 2026-11-29 gives P1 a factor 6 to 14 over the shipped policy.",
      this_run="Reachable through MethodParams::stages. UC-C5: in 2D both policies reject steps from 9216 unknowns and are 8 to 100 times slower than the sparse client; in 3D the policy P2 is the fastest route of the four (1.5 to 5.5 times faster than the sparse client from 12^3 to 24^3)."),
 dict(id="L4", name="Separable (Fourier) stage solver on the sphere and the box", pattern=r"separable|fourier|longitude",
      reach="facade-opt-in", families=["rodas5p"],
      evidence="Exact stage solves for a declared constant-coefficient operator; run of 2026-11-24.",
      this_run="Reachable through MethodParams::separable."),
 dict(id="L5", name="Sparse direct LU", pattern=r"sparse_direct|stage_clients/sparse_lu",
      reach="crate-only", families=["rodas5p"],
      evidence="Kernel used by tests only; the stage client was a one-line stub.",
      this_run="Stage client implemented (coloured JVP assembly, one symbolic analysis). Agrees with the dense driver step for step. Fastest route of UC-C5 in 2D at every size; in 3D second to the matrix-free policy P2. Not yet in the facade. UC-C6: the numeric path of the LU can be stated; below about 10^4 unknowns in 2D the library selects the simplicial path, and the supernodal path is 1.35 to 3.3 times faster end to end there."),
 dict(id="L6", name="Structured and Schur stage solvers (graph Schur, bordered, low rank, collective)", pattern=r"graph_schur|structured|bordered|low_rank|collective_direct|schur",
      reach="facade-opt-in", families=["rodas5p"],
      evidence="Own front doors (structured, graph_schur, low_rank_endpoint).", this_run="Not run. Not reachable through the registry (plan node UC-P3)."),
 dict(id="L7", name="Krylov recycling and shifted families (GCRO-DR, block GMRES, shared-shift jet and policy, secant preconditioner)", pattern=r"gcrodr|block_gmres|shared_shift|secant_preconditioner|recycl",
      reach="crate-only", families=["rodas5p"],
      evidence="GCRO-DR negative (L-0046 to L-0058), shared basis negative (L-0315), secant preconditioner without a driver.",
      this_run="E5: with a stale factor as preconditioner the remainder is not of low rank; a shared space does not remove it."),
 dict(id="L8", name="Polynomial, Leja and Chebyshev actions and resolvents", pattern=r"leja_action|polynomial_action|polynomial_resolvent|chebyshev|laguerre",
      reach="crate-only", families=["exponential"],
      evidence="Research only by their own headers; no integrator calls them.", this_run="Not run."),
 dict(id="L9", name="Stage client kit (coloured and threaded assembly, speculative Jacobian, threaded reuse, timing)", pattern=r"stage_clients/(assembly|speculative|dense_lu_reuse|timed)",
      reach="crate-only", families=["rodas5p"],
      evidence="Parallel finite-difference Jacobian pays only when the right-hand side dominates (L-0331); speculative Jacobian failed an ill-posed gate (L-0316).",
      this_run="The sparse client reuses the pattern and the colouring of the assembly client."),
 # ------------------------------------------------------- control and certification
 dict(id="C1", name="FRG observation, guard and goal layer (v0.3 N01 to N14)", pattern=r"frg_",
      reach="crate-only", families=["rodas5p"],
      evidence="18 integration binaries, 108 tests in the N14 package; closed with NO_SOLVER_RELEASE.", this_run="Audited, not run."),
 dict(id="C2", name="Certificates and enclosures", pattern=r"certif|enclosure|outward|interval|nonnormal_certificate|trace_certificate",
      reach="crate-only", families=["rodas5p"],
      evidence="Mixed ledger record; several certificates are diagnostics by their own headers.", this_run="Not run."),
 dict(id="C3", name="Causal and transactional control, error budgets", pattern=r"causal|transaction|budget",
      reach="crate-only", families=["rodas5p"], evidence="Research controllers; the native solver is unchanged by them.", this_run="Not run."),
 dict(id="C4", name="Step-size and stage-target controllers", pattern=r"controller|stage_target|path_controller",
      reach="facade-opt-in", families=["rodas5p"],
      evidence="PredictiveCapped and CoupledGuarded negative (L-0090 to L-0098).",
      this_run="E4: a step dead band [0.9, 1.6) is what makes a frozen factor useful for a W method; no native controller has one."),
 dict(id="C5", name="Events, dense output, polynomial events", pattern=r"event|dense_output|interpol",
      reach="default", families=["rodas5p"], evidence="Protected fast dense drivers.", this_run="Unchanged."),
 dict(id="C6", name="Adjoints and dual weights", pattern=r"adjoint|dual",
      reach="facade-opt-in", families=["rodas5p"], evidence="M2 and spatial adjoint contracts.", this_run="Not run."),
 # ------------------------------------------------------------ structure of problems
 dict(id="S1", name="Method of lines on Cartesian grids and the sphere", pattern=r"(^|/)mol/|spatial|sphere|cartesian|gray_scott",
      reach="facade-opt-in", families=["rodas5p", "dopri5"],
      evidence="Original spatial gates C1, C2, C7 failed (1.785, 1.489, 1.333 against 1.9) and are preserved.",
      this_run="UC-C5 adds a non-separable test problem and measures four stage linear algebra routes on it: the sparse client leads in 2D, the matrix-free policy P2 in 3D."),
 dict(id="S2", name="Oscillatory structure (packets, collective models, damped moments)", pattern=r"packet|collective_model|damped|oscillat|modal",
      reach="crate-only", families=["lawson", "rodas5p"], evidence="Declared-model research kernels.", this_run="Not run."),
 dict(id="S3", name="Homotopy and continuation", pattern=r"homotopy|continuation|fixed_point|quadratic_branch",
      reach="crate-only", families=["rodas5p"], evidence="Negative rows L-0008, L-0017.", this_run="Not run."),
 dict(id="S4", name="Stage and ensemble parallelism", pattern=r"stage_batch|small_batch|ensemble|parallel",
      reach="crate-only", families=["rodas5p", "dopri5"], evidence="Lane batch 0.93 (L-0089); Schwarz stage chain negative (L-0304).", this_run="Not run."),
 dict(id="S5", name="Retro dictionary, WARP pencils, invariant module, chart transport", pattern=r"retro|warp|invariant_module|chart",
      reach="crate-only", families=["rodas5p"], evidence="Research only by their own headers.", this_run="Not run."),
 dict(id="S6", name="Registry, router and selection evidence", pattern=r"selection|registry|router|unified|work_model|analyzer",
      reach="default", families=["all"],
      evidence="Nine catalog entries; typed plans and refusals; opt-in ranking with fallback.",
      this_run="MethodParams gains stages, separable and lagged_relaxation; no default changed."),
]

# pairs: (unit a, unit b, status, note); status: tried-positive | tried-negative | never | ruled-out
PAIRS = [
 ("I6", "L1", "tried-negative", "Stored dense factor as preconditioner of exact stage solves: count gate passes with transport, cost negative (UC-C3, UC-N3-local)."),
 ("I6", "L5", "ruled-out", "Stored sparse factor: on the supernodal path the regime inequality gives every lagged arm at least 1.22 in 2D and the Cayley arm 0.81 to 1.64 in 3D (UC_REGIME_THRESHOLDS.json; a prediction), and in 3D the fresh sparse route is itself 1.5 to 5.5 times slower than the matrix-free policy P2 (UC-C5). On the simplicial path in 2D the inequality is reached (Cayley 0.64 to 1.41); stating the supernodal path is the measured remedy there (UC-C6)."),
 ("I6", "L7", "ruled-out", "Shared Krylov space over a stale factor: the remainder has full rank above the stage tolerance (E5)."),
 ("I6", "L3", "tried-negative", "GMRES with the stored factor (b1b) is invariant under the scalar relaxation; the transport as its preconditioner was not run."),
 ("I7", "C4", "never", "W5 table, frozen Jacobian, held step: emulated in E4 and E7; needs a native controller with a dead band."),
 ("I7", "L5", "never", "The same on a sparse factor in 2D and 3D: the candidate with the best emulated profile for parabolic problems (plan node UC-W1)."),
 ("I7", "L4", "never", "A W method with the separable operator as its matrix needs no Jacobian at all for a reaction-diffusion problem (plan node UC-W2)."),
 ("I3", "L5", "never", "Peer W method on a sparse factor: the stale-step argument of section 6.7 applies; PPSW1 has a dense backend only."),
 ("I3", "L4", "never", "Peer W method with the separable operator as its matrix."),
 ("I1", "L5", "tried-positive", "RODAS5P with the sparse stage client: fastest route in 2D (UC-C5)."),
 ("I1", "L4", "tried-positive", "RODAS5P with the separable stage solver (run of 2026-11-24)."),
 ("I1", "L6", "tried-positive", "RODAS5P with structured stage solvers through their own front doors."),
 ("L5", "L9", "never", "Coloured finite differences instead of a JVP for the sparse client (the assembly client has the code; plan node UC-P1)."),
 ("L5", "C5", "never", "Sparse route with dense output and events (the client driver returns end points only)."),
 ("L3", "L5", "never", "Sparse factor of an old state as preconditioner of the matrix-free route (incomplete or exact). The matrix-free route has no preconditioner slot in the facade."),
 ("L3", "L4", "never", "Separable operator as preconditioner of GMRES for a variable-coefficient problem: the standard remedy for the failure seen in UC-C5."),
 ("I5", "L5", "never", "Exponential Rosenbrock with a rational (shift-invert) Krylov space on the sparse factor."),
 ("I5", "L8", "never", "PEXPRB with the Leja action instead of the fused Krylov kernel (allocation-free by construction)."),
 ("C1", "I6", "never", "FRG guard as the stopping rule of the lagged iteration instead of the fixed stage targets."),
 ("C4", "I1", "tried-negative", "PredictiveCapped and CoupledGuarded on the protected method (L-0090 to L-0098)."),
 ("S4", "L5", "never", "Factor once, solve the eight stage right-hand sides of a level tableau as one block (the sparse solver takes one vector today)."),
 ("S1", "L5", "tried-positive", "Non-separable grid problem on the sparse route: leads in 2D, not in 3D (UC-C5)."),
 ("S1", "L6", "never", "Graph Schur ordering on a 3D grid against faer's default ordering."),
 ("L7", "L4", "never", "Invariant-module chart or shared-shift jet around the separable operator."),
]

SHORTLIST = [
 dict(rank=1, pair=["I1", "L5"], title="Sparse direct route in the facade and the registry",
      why="Measured: fastest stage linear algebra on a non-separable grid in 2D at every size (2.4 to 36 times the banded driver, 1.9 to 87 times the better matrix-free policy); the method is unchanged, only the elimination differs.", plan="UC-P1"),
 dict(rank=2, pair=["L3", "L4"], title="Separable operator as a preconditioner of the matrix-free route",
      why="In 3D the matrix-free policy P2 is already the fastest route; in 2D both policies reject steps from 9216 unknowns. A preconditioner is what keeps the 3D lead as the grid grows; the operator and its exact solver exist.", plan="UC-P2"),
 dict(rank=3, pair=["I7", "L5"], title="W5 table with a frozen sparse factor and a held step",
      why="Emulated on the Brusselator (E7, interpolated at matched error): the D6 table needs 0.60 to 0.72 of the steps of RODAS5P at error 1e-6 and 0.74 to 1.05 at 1e-8, 0.08 to 0.28 factorizations per step, 8 to 16 Jacobians per run, no extra solve when the step changes. Fails on stiff nonlinear problems; the route must be refused there. Target: 2D.", plan="UC-W1"),
 dict(rank=4, pair=["I7", "L4"], title="W method with the separable operator as its matrix",
      why="No Jacobian, no factorization: one transform per stage. Order holds for any matrix; accuracy depends on how much of the stiffness the operator carries.", plan="UC-W2"),
 dict(rank=5, pair=["I5", "L8"], title="PEXPRB with an allocation-free action at large n",
      why="The step and JVP counts are the best in the repository; the time is lost in allocation.", plan="UC-X1"),
]


def main(inv_path, out):
    inv = json.load(open(inv_path))
    units = []
    for u in UNITS:
        rx = re.compile(u["pattern"])
        mods = [m for m in inv["modules"] if rx.search(m["path"])]
        verdicts = collections.Counter(x.split(":")[1] for m in mods for x in m["ledger"])
        units.append({
            "id": u["id"], "name": u["name"], "reach_today": u["reach"], "solver_families": u["families"],
            "module_pattern": u["pattern"], "modules": len(mods), "lines": sum(m["lines"] for m in mods),
            "reach_counts": dict(collections.Counter(m["reach"] for m in mods)),
            "exercise_counts": dict(collections.Counter(m["exercise"] for m in mods)),
            "ledger_verdicts_on_modules": dict(verdicts),
            "evidence_before_this_run": u["evidence"], "this_run": u["this_run"],
            "largest_modules": [m["path"] for m in sorted(mods, key=lambda m: -m["lines"])[:5]],
        })
    json.dump({
        "schema": "vigilode.uc20261201.capability-matrix.v1",
        "basis": "aggregates from results/MODULE_INVENTORY.json (static, name level); text fields are audit statements of this run",
        "reach_legend": {"default": "on a default route", "facade-opt-in": "own facade entry point",
                         "registry": "MethodRegistry catalog entry", "crate-only": "integrator, core or krylov crate only",
                         "isolated": "no consumer outside its tests", "stub": "placeholder",
                         "docs-only": "tables and offline scripts under docs/, no crate module"},
        "inventory_commit": "f16a45f7 (modules added by this run are not in the aggregates)",
        "units": units,
        "pairs": [{"a": a, "b": b, "status": s, "note": n} for a, b, s, n in PAIRS],
        "pair_counts": dict(collections.Counter(s for _, _, s, _ in PAIRS)),
        "shortlist": SHORTLIST,
    }, open(out, "w"), indent=1)
    for u in units:
        print(f"{u['id']:3s} {u['modules']:3d} modules {u['lines']:6d} lines  {u['name']}")


if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2])
