# Wave03 R6: Counterexamples & Refutation Witnesses

- **`W-W3-R6-01`** (DD-seed vs DD-08): theta^2(1-theta)^2 bubble has p'(1/2)=0 (DD-seed blind, err=1/16) while DD-08 at {1/3,2/3} estimates 2/27 > 1/16.
- **`W-W3-R6-02`** (DD-08 non-certificate boundary): Exact quartic q(theta)=(2/9)t-(13/18)t^2+t^3-(1/2)t^4 has q(0)=q(1)=0, q'(1/3)=q'(1/2)=q'(2/3)=0, q(1/2)=7/288.
- **`W-W3-R6-03`** (#02 unfiltered dense defect): R_unfiltered(-1000)=500.0 diverges linearly as z->-inf vs R_W->1/(2 gamma)=2.359.
- **`W-W3-R6-04`** (#05 dual-weighted in full-state W3): Rank-1 covector c=(1,0) misses orthogonal error (0, theta(1-theta)); full-rank transpose costs O(n) solves and needs J^T.
- **`W-W3-R6-05`** (#06/#12 order-1 deg=12/16 & #09 damped-packet): Order-1 cap + >10,000 steps on IMEX-6 for deg=12/16; CollectiveModel-only domain + Vec allocs for damped-packet.
- **`W-W3-R6-06`** (#07/#10 under-relaxed RESIDUAL_LIFT): Uncancelled (1-omega)^m factors 1/2 and 1/16 destroy stiff PR2 order lift at identical sweep cost.
