# VigilODE next-version 계획의 1차 문헌 확인

확인일: 2026-11-30 (Asia/Seoul). 범위: 첨부 FRG 전달서와 D8/D10에서 새 개발계획에 실제로 필요한 선행 근거 9건. 전면적인 novelty review나 수치 구현 검증은 수행하지 않았다. 모든 아래 기술적 채택은 원 논문 또는 원 정리집의 본문과 대조했다. Exa, Parallel, SciSpace는 탐색에 사용했고, 인용할 원문은 별도로 열었다.

## 계획에 바로 적용할 결론

1. **Residual → output → guard → global goal을 별도의 계약으로 연결한다.** 잔차를 계산하는 기능과 전역 ODE 오차를 둘러싸는 기능은 서로 다른 증명 의무를 가진다. 기존 adjoint 문헌은 후자의 토대지만, FRG의 stage coupling, actual readout row, approximate dual residual, nonlinear remainder, rounding enclosure는 첨부에서 직접 유도한 내용으로 표시해야 한다.
2. **전역 보증은 선택한 reference를 고정한다.** Exact-stage discrete method를 reference로 택하면 inexact solve의 오염을 제어할 수 있다. Exact ODE flow와의 차이는 별도 flow-minus-method defect 또는 whole-slab reconstruction residual을 요구한다. 개발계획의 두 경로를 같은 오류 port로 합산하면 이중계상이 생길 수 있으므로 하나를 기본 경로로 고정하고 다른 경로의 증거 상태를 명시한다.
3. **Finite closure와 runtime benefit을 각각 시험한다.** Noetherian/annihilator 정리는 유한 관계 또는 관측 module의 안정화를 지원한다. 실제 IEEE reduction, inverse gain, guard/state factorization과 속도 향상은 해당 정리의 자동 귀결이 아니다. 따라서 작은 exact algebra fixture와 실제 solver benchmark를 별도 acceptance 조건으로 둔다.
4. **Physical events와 accept/reject transitions는 별도 모델이다.** Saltation의 횡단성·동일 event sequence·유한 event 조건은 physical-event adapter에만 사용한다. Adaptive controller에는 실제 memory/history와 threshold interval의 계약을 사용한다.

## 채택 문헌과 정확한 사용 범위

| ID | 원전 / 직접 확인 지점 | 채택할 내용 | 계획에 연결할 의무와 한계 |
|---|---|---|---|
| LIT-01 | [Stacks Project, Lemma 10.31.1, tag 00FN](https://stacks.math.columbia.edu/tag/00FN) | Noetherian ring의 finite type extension과 임의 localization은 Noetherian이다. | FRG V6의 relation-ideal 안정화에 쓰이는 전제. 공통 localization을 각 pullback이 보존하는지 확인해야 한다. Observation subalgebra의 finite generation, 실수 공통 domain, inverse norm margin은 별도다. |
| LIT-02 | [Stacks Project, §10.16, Lemma 10.16.1, tag 05G6](https://stacks.math.columbia.edu/tag/05G6) | Commutative coefficient ring에서 characteristic polynomial이 행렬을 annihilate한다. | 고정 finite operator family의 word-observation module과 resolvent descent에 필요한 polynomial identity. Denominator가 unit이라는 대수 조건과 analytic inverse-gain bound를 분리한다. 일반 adaptive/nonlinear family의 무조건 finite reduction은 채택하지 않는다. |
| LIT-03 | Yang Cao, Linda Petzold, *A Posteriori Error Estimation and Global Error Control for Ordinary Differential Equations by the Adjoint Method*, SIAM J. Sci. Comput. 26(2), 359–374 (2004), DOI 10.1137/S1064827503420969. [저자 PDF](https://people.cs.vt.edu/~ycao/publication/siam_42096.pdf), §2.1, (4)–(7); §2.2–2.3도 범위 확인. | Adjoint pairing을 통해 perturbation과 terminal scalar goal error를 연결하는 토대. | 논문의 비선형 식은 고차 remainder를 포함하며 vector-norm 추정에는 small-sample probability가 등장한다. 첨부 V2–V4의 명시적 remainder/dual/evaluation bound를 직접 구현한다. Probabilistic estimate를 deterministic enclosure로 전환하지 않는다. Residual 부호는 첨부 convention으로 직접 유도한다. |
| LIT-04 | Hendrik Ranocha, Jan Giesselmann, *Stability of step size control based on a posteriori error estimates*, [arXiv:2307.12677v3](https://arxiv.org/html/2307.12677v3), §2.1 Lemma 2.1, (2.7)–(2.10), §3 controller analysis. DOI 10.1007/s44207-024-00001-0 (2024). | 충분히 regular한 reconstruction과 one-sided Lipschitz bound로 residual 기반 전역 오차 상계를 얻는다. Controller의 history/estimator dependence는 분석 대상이다. | 논문의 residual은 reconstruction derivative minus vector field라서 첨부의 반대 부호와 대응시켜야 한다. Explicit RK에 대한 I/PI/PID 안정성 결과를 모든 VigilODE controller로 가져오지 않는다. Moving metric과 jumps는 첨부의 추가 유도·구현 의무다. |
| LIT-05 | R. I. McLachlan, K. Modin, H. Munthe-Kaas, O. Verdier, *B-series methods are exactly the affine equivariant methods*, [arXiv:1409.1019v2](https://arxiv.org/html/1409.1019v2), Definitions 2.1–2.3, Theorem 2.4. Numer. Math. 133, 599–622 (2016), DOI 10.1007/s00211-015-0753-2. | 모든 차원의 smooth integrator-map sequence와 affine-relatedness 사이의 B-series characterization. | Linear/affine connection의 선행 토대. Nonlinear chart transformation 또는 controller를 포함한 full adaptive state에 대한 자동 자연성을 제공하지 않는다. FRG nonlinear coordinate node는 finite-step chart defect와 Jacobian curvature를 별도 계산해야 한다. |
| LIT-06 | Nathan J. Kong, J. Joe Payne, James Zhu, Aaron M. Johnson, *Saltation Matrices: The Essential Tool for Linearizing Hybrid Dynamical Systems*, [arXiv:2306.06862v1](https://arxiv.org/html/2306.06862v1), §III-A, Definition 2, (2), (11); §III-B. 출판본 Proceedings of the IEEE 112, 585–608 (2024), DOI 10.1109/JPROC.2024.3440211. | Event-time variation을 포함하는 first-order reset sensitivity, differentiable guards/resets와 transverse crossing 조건. | 같은 isolated physical event, 분모의 비영성, finite event count, 명시적 nonlinear remainder를 계약에 둔다. Runtime accept/reject branch를 같은 saltation 식으로 미분하지 않는다. 첨부가 비교한 v1을 인용하며 v3는 존재·출판 metadata 교차확인에만 사용했다. |
| LIT-07 | Paul Tranquilli, Adrian Sandu, *Rosenbrock–Krylov Methods for Large Systems of Differential Equations*, [arXiv:1305.5481v2 PDF](https://arxiv.org/pdf/1305.5481), (1.2), §3, Lemmas 3.1–3.2, Theorems 3.6–3.7. SIAM J. Sci. Comput. 36, A1313–A1338 (2014), DOI 10.1137/130923336. | K-stage output는 y + Σ b_i k_i이고, approximate Jacobian과 Krylov construction이 order conditions의 일부다. W-tree와 Krylov-specific recoloring을 구별한다. | 일반 frozen approximate Jacobian을 exact-J 또는 Rosenbrock-K와 같은 것으로 취급하지 않는다. RODAS5P의 실제 tableau/derivative contracts를 먼저 고정한다. 첨부 mass-form으로의 확장은 source-specific direct derivation이다. |
| LIT-08 | Paul Tranquilli, Ross Glandon, Adrian Sandu, *Adaptive Krylov-Type Time Integration Methods*, [arXiv:1910.02514v1](https://arxiv.org/html/1910.02514v1), §4.1 Theorem 1, Corollary 1, §4.2. | Rosenbrock-K stage residual 식, residual 기반 Krylov basis adaptation, stage-RHS enrichment를 제시한다. | Residual-controlled inner policy는 이미 선행 접근이다. 해당 알고리즘의 residual formula를 VigilODE GMRES/target residual로 그대로 대체하지 않고 연산자·부호·projection contract를 대응시킨다. 선행 성능 결과는 새 구현의 speedup 증거로 쓰지 않는다. |
| LIT-09 | Abhijit Biswas, David Ketcheson, Benjamin Seibold, David Shirokoff, *Algebraic Structure of the Weak Stage Order Conditions for Runge–Kutta Methods*, [arXiv:2204.03603v2 PDF](https://arxiv.org/pdf/2204.03603), Definition 1.1, (4), Lemma 3.4. SIAM J. Numer. Anal. 62, 48–72 (2024), DOI 10.1137/22M1483943. | WSO 조건 bᵀ Aʲ τ⁽ᵏ⁾=0와 관련 invariant subspace의 직교성은 stage-defect observability를 분석하는 토대다. | Time-independent linear stiff 설정을 중심으로 하는 WSO 동기를 재사용한다. General nonlinear convergence나 원래 공간 수렴 C1/C2/C7의 해결을 이 정리로 선언하지 않는다. 새 시간 수렴/공간 수렴 데이터를 구분해 요구한다. |

## 상태와 provenance

| 근거 종류 | 이번 계획에서의 지위 |
|---|---|
| 위 원전의 지정된 정리·식 | literature-supported; 실제 본문 대조 |
| 첨부 FRG V1–V6와 typed contracts | 전달서의 명시적 전제 아래 derived; 기존 exact checks는 유한 예제 근거 |
| 새 Rust receipt/provider/controller 설계 | proposed; 구현·실행 전 |
| Coverage, speedup, spatial-order recovery, global certificate runtime | unresolved; 해당 노드의 실제 실행으로 판정 |

### 탐색 기록

- Exa: saltation primary manuscript 검색 1회, `numResults=5` (sources_reviewed=5). 반환된 v3와 출판 metadata를 첨부의 pinned v1과 구별했다.
- Parallel: adjoint/residual 문헌 탐색 1회, 원전 2개 대상, session `session_2f1501a87a548bbcd5c5d38790f90481`. 결과의 publisher online date와 journal volume year가 달라 2004 volume year와 원 PDF를 채택했다.
- SciSpace: residual-based Krylov 논문 탐색 1회, 5 results. 동일 논문의 repository year 2022, arXiv year 2013, journal year 2014가 섞여 있어 최종 bibliographic identity는 원문/학술지 citation으로 고정했다. SciSpace entry 자체로 theorem을 검증하지 않았다.
- 원전 열람: Stacks 2건, author PDF 1건, arXiv 6건. WSO의 versioned PDF endpoint는 첫 fetch에서 실패했으나 canonical PDF가 v2(2024-02-03)임을 본문으로 확인했다.

### Parent가 재열람할 source references

| ID | source reference |
|---|---|
| LIT-01 | turn781255816view0 |
| LIT-02 | turn781255816view1 |
| LIT-03 | turn781255816view2; turn938950466view0 |
| LIT-04 | turn781255816view3; turn512495948view1 |
| LIT-05 | turn290822425view1; turn389218171view3; turn938950466view4 |
| LIT-06 | turn290822425view0; turn389218171view4; turn938950466view3 |
| LIT-07 | turn290822425view2; turn389218171view5 |
| LIT-08 | turn389218171view1; turn267533840view0 |
| LIT-09 | turn389218171view2; turn938950466view2; turn267533840view1 |

이 표는 내부 retrieval provenance이며 출판용 본문에서는 위 실제 URL/DOI를 인용한다. Parent가 최종 채팅에 웹 citation을 넣을 때는 해당 원문을 직접 다시 열어 확인해야 한다.
