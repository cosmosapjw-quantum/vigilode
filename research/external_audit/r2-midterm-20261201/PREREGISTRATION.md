# 사전등록 — VigilODE R2 중간 종결버전 독립 감사 (감사 실험)

작성 2026-12-01 (KST). 이 문서는 실험 실행 전에 commit한다. 이후 변경은 파일 끝 "변경 기록"에만 추가한다.
감사 base: commit `6dc321626720806ff659edc54bd583ee52dae460`, tree `6dad86c299f709001599d771d0bf43c0cc224dc5`. RC2: `efcad405a62f8cdd6b4ca8afb84e2f3ea296cf76`.
기계 정체성: `SOURCE_IDENTITY.json` (원격·worktree·binary sha256·보존 manifest). 사용자 승인: 2026-12-01 계획 승인.

## 1. 성격과 금지 사항

- 이 실험은 R2-N06 등의 사후 수정이 아니다. N06의 raw evidence, 분류(unmatched, NO_ELIGIBLE), 가중치 파일은 바꾸지 않는다.
- 근거 상태: established / derived / numerically checked / implementation-verified / literature-supported / conjectural / unresolved / blocked.
- 도구·자원 문제는 수학적 실패로 적지 않는다. 시간이 다 된 계산은 미확정으로 남긴다. 재실행은 하지 않는다(명시된 반복 제외).
- 핵심 주장은 원자료·소스·독립 계산에서 다시 낸다. 요약 보고서 인용은 근거가 아니다.
- 소유자 지시로 부를 수 있는 것은 원문 인용이 있는 것뿐이다. 없으면 "확인 불가"로 적는다.

## 2. 실행 전 이미 본 값 (사전 관측, 맹검 아님)

1. 64x128 rtol 1e-6에서 candidate와 RC2 endpoint 차이는 가중 최대 3.2e-8 (원자료에서 계산).
2. UC-S1 `UC_S1_64x128.jsonl`: "error_tol_units" 기준 sparse 0.00795 @1e-4, 0.0321 @1e-6; matrix-free 3.9e-7 @1e-4, 2.3e-5 @1e-6 (기준해가 sparse rtol 1e-10 자기참조라 1e-10 미만은 의미 없음). 이 값에서 예상되는 candidate 오차: 약 7.95e-7(64,1e-4), 3.2e-8(64,1e-6). RC2·P1의 오차는 candidate보다 작을 것으로 예상된다(약 1e-11~1e-10).
3. N04: g=8/25에서 θ 전체에 대한 스캔을 봤다. `|R_θ(-∞)|>1` 구간이 [1/3, 0.498), (0.542, 0.852)에 있고 θ≥0.852에서는 ≤1이었다(수치 스캔). 사전등록 대상에서 이 값은 제외하고 정확 계산으로만 보고한다.
4. N05 six/greedy 중앙값 1.0233 [0.860, 1.077], sparse-old/P2 1.8476 [1.793, 1.946], N03 B/native case별 중앙값, N02 native/reuse 0.376, 동결 manifest 불일치 위치, N02의 Amdahl 값 1.0656.
5. `RLIMIT_CPU` soft=hard 예비 재현은 -9(SIGKILL).
6. 커널·프로세스 상태: 호스트 부하 17~27 (2026-12-01 20:45~21:30). 시간 실험은 부하를 기록하고 8을 넘으면 시간 결론을 쓰지 않는다.

## 3. 계획 승인 후 받은 독립 반박 검토 (Plan agent, 읽기 전용)과 처리

| 지적 | 처리 |
|---|---|
| E3/E4가 RC2·P1(서로 bitwise 동일)만 비교하면 허수아비 비교가 됨. p2-separable 팔과 기본 경로가 빠짐 | 수용. E4를 공개 API harness(sparse, p2-separable, 기본 `Rodas5p::solve`(패턴 선언 시 banded LU), matrix-free)로 다시 설계. RC2/P1 장시간 재실행은 삭제 |
| 달성 오차를 모르고 시간비를 말하면 안 됨. N06 규칙은 예측 가능하게 unmatched | 수용. 시간비는 오차 구간이 겹치는 구간에서만, work-precision 곡선으로 탐색적 보고. N06 규칙·Pareto·목표달성 세 규칙을 전부 네 행에 보고(뒤의 둘은 사후) |
| E8(b)는 스캔 뒤 고른 창. E8(c)는 방법 탐색 | (b)를 `[1/3, 3]` 전체 θ에서 `|R|≤1` 구간의 정확 분해로 바꾸고 판정을 붙이지 않음. (c) 삭제 |
| 0절 사실의 오류 | 표 4에 정정 |
| 판정 규칙이 없음 | 5·6절에 추가 |
| E5는 10배 규칙으로 판단 불가 | 10%(전체 `solve_sparse` CPU 시간 또는 명령 수) 규칙과 peak 메모리 기준으로 변경, 전체 호출을 측정 |
| 부하·cap 문제 | 부하 8 초과면 시간 결론 금지. RC2 96x192 실행 삭제. 총 6시간, 축소 순서 명시 |
| 작업 원장·bitwise 재현이 빠짐, E1 규칙이 공허 | E0b(원장·bitwise)와 E1의 실제 double 대 mpmath 오차, RHS 한계, 정규화 backward error 추가. E1은 확증용이 아니라 진단용(confirmatory)으로 표시 |
| E2 사양 부족 | atol=1e-3·rtol, mxstep, TSTOP, 수용 `d ≤ target/100`, 바닥값 별도 보고. 시간적분만 독립이며 공간 이산화(면 계수·y0·면적)는 native와 같은 식 |
| E6/E7 갈림길 | 노드당 대안 1개(allocation 조항 삭제)만, 탐색적으로 표시. N05 원문 규칙은 저장 자료로는 계산 불가하므로 "사후 측정 필요"로 처리. MathHarness는 재현 + 대안 1개 + 측정값 서술표 |
| push 규칙 | 계획 7절에서 명시적으로 승인받음(한 브랜치 한정). 거부되면 시도하지 않음 |
| 유한성 | 최종 주장은 최대 12개, 두 관점 검토 1회. 반박은 path:line 또는 수치를 대는 것만 유효 |

확인 결과 반박 중 1건은 틀렸다: RC2 릴리스 노트(`~/vigilode-preserved/20261129-vr6c-prerelease-publication/RELEASE_NOTES.md:20`)에 "Generic P1/custom MOL, opaque JVP/FD ... remain outside this scoped qualification" 문구가 있다.

## 4. 0절(계획 정찰 사실) 정정

- 13행: facade는 lagged를 registry adapter로 호출한다(`V/selection/adapters.rs:266-284`). FRG·W5는 facade에서 참조하지 않지만 `integrate.rs:1021`이 `frg_guard::actual_accepts`를 부른다(식은 RC2와 동일). RC2→R2 diff는 V03-FRG와 UC를 포함하므로 "R2 단독" 소스 증가는 별도로 센다.
- 10행: P3의 값과 P6의 정확값을 포함한다. affine 8행의 pooled fallback은 29/165 = 17.6%로 gate 0.1을 넘는다.
- 6행: 96x192의 1434~2200초는 클라우드 호스트(2코어, rustc 1.97)이며 다른 팔이다. 64x128의 168초는 로컬 rtol 1e-4 matrix-free다.
- 4행: "required for promotion"은 R2-N02 계약(2c29a118)에 있다. 노드별 zero-allocation gate는 2026-10-05 `spd02_lu_column_extents_20261005/PREREGISTRATION.md`까지 거슬러 올라간다. 10-17 AGENTS.md는 git에 없는 로컬 파일이고 시각은 파일 mtime이다.
- 5행: 96x192에서는 RHS 검사도 8.79e-10 > 5e-10으로 실패했다.
- 11행: θ 창은 [0.852, 3]까지 이어진다. 정확 계산은 E8에서 보고한다.

## 5. 실험

공통: 고정 core(`taskset`), wall·CPU·메모리 cap, 명령·binary sha256·stdout hash 기록. 시간 실험은 wall과 CPU time을 함께 적고 부하(1분)와 함께 짝지어 반복한다. 무작위 시드 20261201.

- **E0b 작업 원장과 재현성.** N06 candidate binary(sha256 9fd3483b…)를 4행 각 1회 다시 실행해 endpoint·counter가 기록과 bitwise 같은지 비교. 저장된 JSON에서 attempts = accepted + rejected, callback 대 native counter, factor·solve·JVP 관계를 재계산. RC2 binary는 64x128@1e-6 1회(약 82초) 같은지 확인. 불일치는 그대로 보고.
- **E0 (서술, 1줄).** -9의 기제: `RLIMIT_CPU`가 soft=hard=120초였고 wall 120.005~120.009초, 같은 조건의 예비 재현 -9. OOM 여부는 확인 가능한 로그가 있을 때만 적는다.
- **E1 (진단).** 행렬 대 face-flux 대 확장정밀도. 실제 double 오차를 mpmath(50자리) 정확값 대비로 재고 성분별 `|A||x|` 척도 backward error와 정규화 비율, RHS 한계(5e-10)와 JVP 한계(5e-12) 각각을 보고. 양성 대조: 계수 1e-9 상대 변조가 flux 검사에서 잡히는가.
- **E2 (reference).** 같은 이산 모형을 SciPy Radau(rtol 1e-10,1e-11,1e-12)와 C CVODE BDF+KLU(rtol 1e-10,1e-11,1e-12,1e-13; atol=1e-3·rtol, mxstep 1e6, tstop 0.2)로 독립 적분(면 계수·y0·면적은 공유, 시간적분만 독립). 64x128, 96x192. 수용: 두 방법 최종 해 차이 d ≤ target/100 (target 1e-4와 1e-6 각각). 각 방법의 자기수렴과 반올림 바닥을 따로 보고. cap run당 3600초.
- **E3 (달성 오차).** N06 저장 endpoint 4+1행과 E4 endpoint의 오차를 E2 reference로 계산(가중 max-norm `|y-y_ref|/(.001+|y_ref|)`). 세 규칙을 모두 보고: (A) N06 match 규칙, (B) Pareto(더 정확하거나 빠르면서 다른 하나가 나쁘지 않음), (C) 목표 달성. (B),(C)는 사후 규칙으로 표시. N06 분류는 바꾸지 않는다.
- **E4 (공개 API 작업-정밀도).** 감사 전용 harness(독립 package, path dependency, 소스 무수정)로 64x128과 96x192에서 sparse(FlopThreshold), p2-separable(matrix-free + separable 전처리), 기본 `Rodas5p::solve`(sparse pattern 선언), matrix-free ColumnTested(64x128 @1e-6 1회)를 rtol 1e-3..1e-8에서 실행. 빠른 팔은 5회, endpoint 저장. 짝지은 시간은 중앙값과 범위, 시간 결론은 부하 ≤ 8이고 2배 초과 차이일 때만. 같은 달성 오차의 비교는 work-precision 로그 보간(겹치는 구간만), 탐색적으로 표시.
- **E5 (allocation).** (a) `SparseDirectSolver` 기반 `refactorize` 반복과 (b) 전체 `solve_sparse` 호출에서 System allocator와 arena allocator를 교대로 측정(CPU time, 명령 수 `perf stat`이 되면 추가). 판정: 전체 호출 CPU 시간 또는 명령 수의 10% 이상이면 allocation은 "물질적 비용", 미만이면 "비물질적". peak 메모리는 기록값을 4096 MiB cap과 비교한다. (c) N05 greedy 대 six-color에서 setup 이후(hot) 할당 차이를 분리 측정해 "except setup explicitly accounted" 문구를 실제로 판정 가능한지 보고.
- **E6 (재계산).** N02·N03·N05의 중앙값·paired bootstrap을 raw에서 독립 구현으로 재현. 노드당 대안은 allocation 조항 삭제 1개만(탐색적). N03은 사전에 정의 가능한 구조 class(affine upper-bidiagonal, N03 문서의 sealed P1..P8)별 결과를 "사전 정의 가능성"과 함께 보고하되 승격 규칙으로 쓰지 않는다.
- **E7 (MathHarness).** 120 이벤트로 posterior 재현, allocation 조항 삭제 대안 1개, 실제 측정값 벡터(시간비, 오차, peak, fallback, 범위)의 서술표. 원 가중치 파일은 수정하지 않는다.
- **E8 (N04).** (a) 안정함수식을 sweep 점화식에서 재유도, p6·m5·gcd·Sturm 근 개수·부호를 Fraction/SymPy와 MathHarness `check sturm`으로 대조. (b) g ∈ {1/4, 3/10, 8/25, 1/3}에서 θ∈[1/3,3]의 `{|R_θ(-∞)|≤1}` 구간을 정확 다항식 Sturm으로 분해해 보고. 판정을 붙이지 않는다. (c) 없음. (d) N03의 bidiagonal 상계 `max_i v_i/s_i`(v 점화식)의 재유도와 무작위·정확 반례 탐색.
- **E9 (사용성).** `--profile measurement -j4`로 선택한 test binary(sparse_direct, sparse_lu client/path, uc_sparse_route, uc_sphere_sparse, r2_sphere_coloring, uc_p3 adapters, release_endpoint, registry_contracts, unified_frontend, default_path_golden) 실행, 사용자형 smoke(상수계수 구면, 2D 상자, 작은 문제)와 실패 입력(잘못된 pattern, NaN, 차원 오류, 음수 구간, tol 0, 0 차원) probe. 기본 경로가 sparse pattern에서 어떤 driver로 가는지 기록. 문서 주장 "모든 할당은 new에서"를 실측과 대조. RC2 배포본은 sha256과 `verify_delivery.py` 무결성만.
- **E11 (동결 증거).** manifest sha256을 payload commit blob과 대조, closeout 이후 수정 검색.
- **E12 (과거 대표 주장 5개).** 오프라인 재계산: V03-N11 시간비, N12 최소 공간 차수, UC-W1 step·wall 비, mid-adversarial external/P1 비, VR3D 중앙값. 저장 원자료가 없으면 "확인 불가".

한도: 총 6시간, 부하 높으면 시간 실험을 뒤로 미룬다. 축소 순서(뒤부터 삭제): E12 → E9의 추가 probe → E4의 넓은 tolerance 점 → E2의 가장 빡빡한 tolerance.

## 6. 판정 규칙

**노드 재판정(N02~N06).** 과거 판정을 그대로 기록하고 감사 판정을 따로 적는다: UPHELD / UPHELD_NARROWER_SCOPE / PROCEDURE_ERROR(규칙과 구현 불일치) / UNRESOLVED / RESTORED(해당 사유로 탈락시킨 것을 되돌림). 규칙: allocation 조항만 삭제한 반사실을 탐색적으로 적용해, 다른 동결 조항이 여전히 실패하면 결과를 UPHELD로 둔다.

**릴리스 범주.** 각 기능·범위를 아래 조건표로 분류한다.
1. 공개 API 존재, 감사 실행에서 선택 test 통과
2. 독립 reference(또는 해석해)로 달성 오차 ≤ 목표(시험 행 전부)
3. 잘못된 입력에서 typed 오류(내 probe에서 panic·hang·조용한 오류 없음)
4. 같은 입력에 대한 기존 RC2 경로보다 비용이 2배 넘게 나쁘지 않음(또는 RC2 경로 부재)
5. 한계가 문서화됨
6. 재현 명령 존재
READY_SCOPED = 1–6 전부 / CONDITIONAL = 1–3 충족 + 4–6 중 하나 이상이 알고리즘 변경 없이 고칠 수 있게 부족 / EXPERIMENTAL_ONLY = 1 충족, 2–4 중 독립 근거 부족 / INCONCLUSIVE = 근거 부족 / BLOCKED_BY_ACTUAL_DEFECT = 내 실행에서 재현된 잘못된 결과·panic·hang·문서와 다른 동작 / NOT_APPLICABLE.
어떤 결과도 "모든 장기 목표 달성"을 조건으로 걸지 않는다.

**주장 확정.** 최종 주장 최대 12개. 주장마다 관점이 다른 독립 검토 2개를 1회만 수행한다. path:line 또는 수치가 있는 반박만 받아들인다.

## 7. 계획 대비 변경

- 축소: E8(c), E10 독립 실험(E2의 CVODE 실행 시간은 맥락으로만 보고), RC2 96x192 실행, P4 시간 실험 재실행. 추가: E0b, E4 재설계, E5(c).
- Workflow 규모: Wave A는 3 agent, Wave B는 주장 검토 1회(최대 6 agent)로 줄인다.
- gate 표의 개수 목표(25개)는 없앤다. N02~N06 판정에 영향을 준 gate와 원조 G0 chain만 적는다.

## 변경 기록

사전등록 본문은 고치지 않았다. 아래는 본문과 다르게 실행했거나 본문 뒤에 추가한 것이다. "결과 후"는 관련 결과를 본 뒤에 정했다는 뜻이다.

### 1차 실행 (2026-12-01 21:27~22:06, 모두 실행 뒤에 기록)

1. **부하.** 1차 실행의 모든 시간 측정은 1분 부하 17~108에서 이뤄졌다. 본문 규칙에 따라 1차 CPU·wall 시간으로는 결론을 쓰지 않는다.
2. **E4 반복 수.** 본문은 빠른 팔 5회, 실제는 3회(matrix-free 팔 1회).
3. **E4 tolerance.** 실행 스크립트를 쓸 때 sparse 1e-9·1e-10, p2-separable 1e-9를 추가했다(보간이 matrix-free 팔의 오차에 닿게 하려는 것).
4. **E2.** Radau 1e-9(64x128)와 CVODE 1e-4~1e-9를 추가 실행했다. Radau 1e-9의 CPU 3274초는 BLAS 다중 스레드 상태에서 잰 값이라 쓰지 않는다.
5. **E5b(결과 후).** E5의 CPU 값이 부하로 흔들려 System/arena 교대 실행을 추가했다. **E5c**는 본문 E5(c)를 구현한 별도 실행 파일이다(`setup_hot`).
6. **E9 probe(결과 후).** 선언 밖 결합 probe 2개(`undeclared_*`)와 통제 probe `probe_accuracy`(28행: 올바른 선언·항목 누락·부호 반대 JVP·선언 밖 결합, 2D 상자, 12x24 구면)를 추가했다. 통제 probe는 이 감사의 초안에 있던 "오차 4배, 스텝 90배" 문장을 검증하려는 것이고, 결과에 따라 그 문장을 고쳤다.
7. **`e4_analysis.py`(결과 후).** CPU 비율과 matrix-free 비교 블록을 추가했다.
8. **Wave A.** 세 검토자(견고성, 수치, 테스트 품질) 중 앞의 둘만 결과를 냈다. 세 번째는 사용자의 전체 정지 지시(2026-12-01 22:06)로 결과 없이 중단되었다. 계획 7절의 "Wave A 3 agent" 가운데 2명의 결과만 쓴다.

### 2차 실행 (2026-12-02, 재개 지시 후, 이 항목을 commit한 뒤 실행)

9. **E4L.** 부하가 3~4로 내려가 본문의 시간 조건(1분 부하 8 이하)을 처음 만족했다. E4와 같은 binary(sha256 294c14c5…)·같은 문제·같은 tolerance를 한 번 더 실행한다. 반복: 빠른 팔(sparse, p2-separable) 5라운드 × 프로세스당 3회, banded 3라운드 × 1회, matrix-free(64x128 @1e-6) 1회. 팔을 라운드마다 교대하고, 시작과 끝의 1분 부하가 모두 8 이하인 행만 쓴다. 시간 결론 규칙은 본문 E4 그대로(중앙값·범위, 2배 초과 차이일 때만). 같은 창에서 CVODE+KLU(E2의 C 프로그램, 64x128·96x192, rtol 1e-6~1e-11)를 3회씩 재서 맥락으로만 보고한다.
10. **E5L.** 같은 창에서 E5b를 8라운드 실행하고 라운드마다 부하를 적는다. 판정 규칙은 본문 E5 그대로(전체 호출 CPU 시간 또는 명령 수의 10%).
11. **E9 확장.** 본문은 선택한 test binary만 실행하도록 되어 있다. 메모리·부하가 허용되면 `vigilode` crate 전체 test를 한 번 실행한다(`cargo test --offline --locked -p vigilode --profile measurement --no-fail-fast`, nice, 동시 빌드 3). 실패가 있으면 목록을 그대로 적고, 실패 원인을 조사하되 소스는 고치지 않는다.
12. 1차 결과는 지우거나 덮어쓰지 않는다. 2차 결과가 1차와 다르면 둘 다 적는다.
13. **E6b(결과 후).** N02·N03·N05의 구간을 문제 단위로 다시 묶은 bootstrap(`e6b_cluster.py`). 작은 표본의 한계를 보이기 위한 서술이고 판정은 바꾸지 않는다.
14. **S(계획에 있던 정적 추적의 구체화).** facade 진입점 주소를 붙잡은 binary 두 개(`reach_default`, `reach_facade`)를 최적화 없이 만들고 링크에 남은 함수로 모듈 도달 여부를 센다(`s_reachability.py`). 실행하지 않는다. 링크 도달은 실행 시 선택보다 넓은 상한이다.
15. **E7b(결과 후).** 저장된 자료만으로 대안 보상(로그 속도비, Pareto 벡터)을 다시 계산한다. 가중치 파일은 읽지도 쓰지도 않는다.
16. **MathHarness.** N04의 g=8/25 정체 한계 부등식(θ=4/5에서 불만족, θ∈[43/50, 2]에서 만족)과 Cayley 전달 항등식을 `prove`로 시도하고 원장 상태만 보고한다. E8 본문의 "판정을 붙이지 않는다"는 그대로다.
17. **RC2 배포본(계획 E9의 확장).** 공개 archive 사본을 임시 폴더에 풀어 `verify_delivery.py`, offline build, quickstart, 배포 계약 test 6개를 한 번 실행한다. 보존 폴더와 RC2 tag는 건드리지 않는다.
18. **추가 probe(실행 뒤 기록).** `pattern_check`: 격자 pattern 제공자의 완전성(야코비안의 0이 아닌 항이 모두 선언되는가), 6색 계획의 유효성, 잘못된 색 계획의 오류 종류, 전처리기 선언이 나쁠 때의 정확도와 비용, 전처리기 차원 오류. 2차 실행 중에 정했고 결과를 본 뒤 고치지 않았다.
19. **소스 호환 확인(실행 뒤 기록).** RC2 사용자 코드(`MethodParams` 구조체 리터럴, `MethodOutputGrid` 전수 match)가 RC2 소스와 R2 소스에서 compile되는지 `cargo check`로 비교한다(`scripts/api_break/`).
20. **공간 차수(실행 뒤 기록).** 기록된 C1·C2·C7 최소 차수를 해당 test 3개로 다시 실행해 값을 대조한다. 실패가 예상되는 test이며 소스는 고치지 않는다.
21. **RC2 선언 pattern 경로(실행 전에 추가).** N06의 RC2 비교군은 JVP만 준 문제였다. RC2가 지원 범위로 선언한 경로(좁은 pattern을 선언한 sparse JVP → 기본 banded LU)를 **RC2 배포 소스 빌드**로 같은 네 행(64x128, 96x192 × rtol 1e-4, 1e-6)에 대해 한 번 실행한다(`scripts/rc2_declared_pattern/`). 질문: 완료하는가, 달성 오차는 얼마인가, sparse direct(R2 HEAD)와 달성 오차가 같은가, 명령 수 비는 얼마인가. 판정 규칙: 완료·오차·명령 수는 부하와 무관하게 보고하고, CPU·wall 시간은 1분 부하 8 이하인 행만 결론에 쓴다. 팔 반복 3회. 이것은 별도의 감사 실험이며 N06의 unmatched 분류를 바꾸지 않는다. 결과를 보고 규칙을 바꾸지 않는다.

### 3차 실행과 검토 뒤 추가 (2026-12-02, 모두 주장 검토(Wave B) 결과를 본 뒤; "결과 후")

22. **RC2 선언 pattern의 낮은 부하 반복.** 항목 21의 첫 실행은 1분 부하가 11~14여서 시간 결론에 쓰지 않았다(오차·명령 수만 사용). 항목 21의 시간 규칙(부하 8 이하)을 그대로 적용해 세 팔(RC2 선언, HEAD banded, HEAD sparse)을 3라운드 교대로 다시 쟀다(`run_lowload.py`, 36/36행 조건 충족). 이 반복은 오차·명령 수 결과를 본 뒤에 정했다.
23. **기본 matrix-free 경로(`mf_default_run.py`).** 검토에서 "D2로 적은 경로가 opt-in `ColumnTested`였다"는 지적을 받아 기본 정책(`Shipped`) 실행을 추가했다. 64x128@1e-6, @1e-4 각 1회, `ColumnTested` 1회. 부하 2.7~8.7에서 쟀고 스텝·선형 실패 수·오차는 부하와 무관하다. 시간은 결론에 쓰지 않는다.
24. **E8 확장.** Sturm 근 개수를 저·고 구간(H_1/2, H_1, [0, 67/200])과 허수축 조건까지 다시 계산했다. 결과가 앞의 판정(θ ∈ [43/50, 2]에서 |R(−∞)| ≤ 1)과 다르지 않은지 확인하려는 것이고 허수축에서 θ > 1.47896(정확 계산, `imag_axis_exact_g_8/25`)에서 조건이 깨지는 점을 새로 보고한다.
25. **도달성 분할(`s_split.py`).** 검토에서 "44.5%가 상한도 하한도 아니다"는 지적을 받아 미도달 줄을 컴파일되지 않는 feature, 선언 파일, 공개 API, feature 전용, test 전용, 나머지로 나눴다.
26. **E7C(`e7c_proposed_weights.py`).** 정책 요구(대안 가중치 제시)에 따라 시간만의 q와 이상 상한을 표로 만들었다. 가중치 파일은 읽거나 쓰지 않았다(기록 사본만 읽음).
27. **문헌 검색 4회.** 일반 웹 검색, 검색어에 프로젝트 이름·개인정보 없음, 본문 미정독(`evidence/literature/SEARCH_RECORD.md`). 판정의 근거로 쓰지 않는다.
28. **E0 스크립트.** 항목 E0(서술)의 −9 재현을 스크립트로 남겼다(`e0_rlimit.py`, 2초 한도).
29. **Wave B 규모.** 본문 7절은 "최대 6 agent"라고 적었다. 실제로는 주장 3묶음 × 관점 2개 = 6명과 누락 점검 1명, 모두 7명을 썼다. 검토는 1회만 했고 반박은 path:line 또는 수치가 있는 것만 받아들였다.
30. **E12.** 처음의 `E12.json`은 스크립트 없이 만든 요약이라 `e12_recompute.py`의 출력(`E12C_recompute.json`)으로 대체했다(`superseded_by`). 값의 차이는 문서에 적었다.
31. **문서 교정.** 검토에서 확인된 초안의 오류 20건 남짓을 고쳤다(`evidence/review/RESPONSES.md` 1절). 판정 중 바뀐 것: N06의 탈락 사유 설명, wall time·할당의 역사, D1·D2의 분류(결함 → 성능·기본값), K4·K9·K10의 글자대로 판정, N02 할당 서술, q의 해석.
32. **스크립트 이식성.** 감사 스크립트 7개의 저장소 경로를 스크립트 위치 기준으로 바꿨다(`AUDIT_REPO_ROOT`). 바꾼 뒤 E1, E3, E6, E6b, E7, E7B, E8, E8D, E11, E12C, E7C를 다시 실행해 저장된 출력과 같은지 확인했다.
33. **미수행(계획에 있었으나 하지 않음).** VR3-D 중앙값의 독립 재계산, 테스트 품질 검토자의 결과, workspace 전체 release test, 시간 창이 허락하지 않은 RC2 회귀 시험.
