# Observation degeneration, Tor and dense-output conditioning

**Supplement status:** derived + finite exact checked; **independent R6 review NOT_RUN**. This bounded leaf is separate from the frozen R4–R5 bundle and completed R6. It reuses established PID/base-change algebra; it claims neither a new Tor theorem nor an optimized solver. Current source HEAD is `472004029d72fbf2b9d6fd2f0ff73c1b5ec2ea7a`, now at `/home/cosmosapjw/vigilode`. No old constructor file or native source was changed.

## Statement and proof

Let C=[b;e7;H0;H1;H2] be the current raw-U readout matrix over Q, using exact rational representations of its parsed binary64 coefficients. Its previously checked rank is five. Set A=Q[λ], let m>=1 be an integer, and define

    F_m = C_(λ,m) = diag(1,1,1,1,λ^m) C : A^8 -> A^5.

This is a degeneration of the **observation family**, not a new tableau, solver, or asserted reachable stage trajectory. λ is dimensionless. Raw U and all five vector-valued consumers have state units. The scalar coefficient algebra acts componentwise on physical state vectors.

Choose a constant rational right inverse R of C and a constant basis N of ker_Q C. Then V=[R N] is in GL_8(Q): applying C to a dependence among its columns kills N and identifies the coefficients of R, after which independence of N finishes the argument. Hence

    F_m V = [diag(1,1,1,1,λ^m)  0].                         (1)

Since A is an integral domain, λ^m x=0 in A implies x=0. Therefore

    K_m=ker_A F_m = N A^3 ≅ A^3,
    T_m=coker_A F_m ≅ A/(λ^m).                              (2)

The kernel module itself is free and flat. The nonflat object here is the torsion cokernel T_m; one must not attribute its behavior to nonflatness of K_m.

For B_ell=A/(λ^ell), ell>=1, the same normal form gives

    ker(F_m⊗_A B_ell) ≅ B_ell^3 ⊕ ann_(B_ell)(λ^m),
    ann_(B_ell)(λ^m)=λ^max(ell−m,0) B_ell,
    dim_Q ann_(B_ell)(λ^m)=min(m,ell).                       (3)

Indeed, in B_ell the monomials 1,λ,...,λ^(ell−1) are a Q-basis; multiplication by λ^m kills exactly those with exponent at least max(ell−m,0). The free resolution

    0 -> A --λ^m--> A -> T_m -> 0

identifies Tor_1^A(T_m,B_ell) with this annihilator. Equivalently, factor F_m through its image I_m. Both K_m and I_m are free. Tensor the sequences 0->K_m->A^8->I_m->0 and 0->I_m->A^5->T_m->0 to obtain

    0 -> K_m⊗B_ell -> ker(F_m⊗B_ell)
      -> Tor_1^A(T_m,B_ell) -> 0.                           (4)

In coordinates (1), the last map extracts the fifth coordinate; the sequence splits using the chosen fifth right-inverse column. For ell=1, specialization λ=0 gains exactly one kernel direction for every m. Thus all m have the same generic row space and the same four-dimensional ordinary special-fiber kernel, while their thickened-fiber profiles min(m,ell) differ. Here “specialization” is algebraic base change at the closed point (λ) of Spec A; no topological equivalence of numerical trajectories is being asserted.

## Actual current-coefficient witness

One 5-by-5 exact solve using the previously stored pivot columns produced v=n/D, with zero-based stage coordinates:

```text
D = 1257395648050492392731038930627316440759098700768707421371362551
n = (
  818118439149996347582049066149160473890086212339485468786688,
  73235722541202896681811747613576992353408977451851052360925184,
  15628020703267860373320042589045617561020785506306748317696000,
 -1286315594806839550113128452176041261211226487873192507473920,
  0, 0, 0, 0
)
```

The multiplication Cv=(0,0,0,0,1)^T was checked exactly. Thus F_m v=λ^m e5. Its first four entries are approximately (0.0006506451970,0.0582439764721,0.0124288808598,−0.0010229998782). At λ=0, v is the additional direction in (4), not a specialization of an A-kernel element. For general ell the additional vectors are λ^j v, max(ell−m,0)<=j<ell, modulo λ^ell.

## Numerical meaning and conditioning

For a completed-record perturbation δU_i=v_i w, where w is any physical state vector, the original main, embedded, H0 and H1 readouts are unchanged, while δ(H2U)=w. Consequently the original quartic satisfies

    δp4(θ)=θ^3(1−θ)w,
    δp4(1/2)=w/16,
    sup_(0<=θ<=1)||δp4(θ)||=(27/256)||w||.                 (5)

The maximum follows from d[θ^3(1−θ)]/dθ=θ²(3−4θ), attained at θ=3/4. Thus discarding the fifth consumer creates a compression gain by changing the observation target and losing part of the represented dense polynomial. It does not preserve original p4.

After extending scalars to R, use the ordinary Euclidean topology and a fixed physical vector norm. For λ≠0, recovering H2U from z5=λ^m H2U requires division by λ^m. The reconstruction norm for that component is exactly |λ|^(−m): this is attained by z5 alone, and the witness v proves the matching lower bound even when the first four consumers are supplied. If their values are exact and ||δz5||<=ε, the dense error bound is (27/256)ε/|λ|^m; a fixed original dense budget therefore requires correspondingly tighter scaled-observation accuracy. The distinct exponents m are invisible to generic rank and ordinary special-fiber rank, but visible both to the jet profiles (3) and to numerical recovery conditioning.

The vector v is a **completed-record witness**. Nothing here proves that U and U+v⊗w are two admissible native stage solutions, that a solver would accept either perturbation, or that a step-map equivalence holds. Valid stage equations, residual budgets, source consumers, replay and original same-error/full-cost G0 remain separate obligations.

## Finite evidence and stop

Only one rational 5-by-5 system was solved. Rank and spark sweeps were not rerun. Twelve monomial controls give the added Q-lengths below:

| m \\ ell | 1 | 2 | 3 | 4 |
|---|---:|---:|---:|---:|
| 1 | 1 | 1 | 1 | 1 |
| 2 | 1 | 2 | 2 | 2 |
| 3 | 1 | 2 | 3 | 3 |

`algebra_specialization_check.py` executed under the prewritten `algebra_specialization_contract.json` using Mathbox's bounded runner: exit 0, status `completed`, runtime 0.069526 s. The manifest validator returned exit 0. Exact output, unchanged input hashes and command argv are preserved in `algebra_specialization_run/evidence.json` and `algebra_specialization_run/manifest.json`; raw logs are adjacent. The script uses Python 3.12.16 standard-library Fraction and integer arithmetic only. This supplement is **not independently reviewed**, and no further extension or solver execution is authorized by its completion.
