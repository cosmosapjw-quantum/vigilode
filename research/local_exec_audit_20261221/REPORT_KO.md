# VigilODE 로컬 실행 결과 점검 (2026-12-21)

- 범위: 감사 커밋 `af020d3e` (2026-12-08) 이후 로컬에서 실행·푸시된 단위 전부 — 수정 단위 `e818ff23`, Epoch v3 MassFast 승격 `f12b5338`, RC 체인 `17064138 … eeef8f42`, 후속 `3e490754` / `7f5ba964` / `f8653d52` / `b18c53d2`.
- 기준 브랜치: `research/vigilode-continuation-exec-20261214` @ `7f5ba964` (crates 트리 `cef5ae9f`, `b18c53d2`와 동일).
- 실행 환경: 클라우드 컨테이너, x86-64 2코어, rustc 1.97.0 (stable). 각 커밋의 소스는 `git archive`로 스크래치 폴더에 풀어 빌드했고(`tar -m`로 수정 시각 초기화), 저장소 파일은 하나도 바꾸지 않았다. 호스트에서는 읽기 명령만 실행했다.
- 거버넌스: official release HOLD 유지, `original_G0_achieved = false`, OQ-6 LOCKED. 이 단위는 기본값·핀·동결 파일을 바꾸지 않는다.

## 1. 판정

기록과 판정은 대부분 재현된다. 그러나 기록에 없는 회귀가 하나 있다. rc-extent 커밋 `bcc65791` (2026-12-13)부터 기본 질량 경로(`MassDenseLuClient`, `MassSafetyMode::SafeDefault`)가 평범한 강성 문제의 선형 풀이를 `ComponentwiseResidualExceeded`로 거부해, 스텝 기각이 폭증하거나 시도 예산을 소진한다. 결과가 틀리지는 않는다(완주한 실행의 참오차는 질량 없는 풀이와 같은 수준). **릴리스 HOLD 유지가 맞고, J20-02(MassFast 통합 승인)는 이 문제의 처리 결정 전까지 보류를 권고한다.**

## 2. 발견 사항

### F1 (MAJOR, 릴리스 차단) — 기본 질량 경로의 오탐 거부

1. 커밋된 테스트 `rodas5p-integrators/tests/mass_fast_client_contracts.rs::nonsingular_diagonal_mass_matches_the_equivalent_ode`
   - 통과: `f12b5338`, `da25e5cd`. 실패: `bcc65791`, `eeef8f42`, `7f5ba964`, `f8653d52` (release·dev·measurement 프로파일 모두 같은 비트).
   - 끝점 0.7158270626634842 대 0.7158270612274026, 상대차 2.0e-9 > 허용 1e-9.
   - 놓친 경위: rc-safe-mass(`da25e5cd`)까지는 이 바이너리를 회귀 목록에 넣었으나 rc-extent의 `regression.sh`부터 빠졌고, 이후 어느 단위도 integrators·vigilode 전체 패키지 테스트를 돌리지 않았다(`f12b5338` 이후 전체 스위트 기록 없음).
2. 공개 API, `Options::default()` 그대로 (`data/logs/*.defaults.log`). `f12b5338`에서는 모든 칸이 "질량 없음"과 같은 시도 횟수.

   | 문제 | 질량 없음 | M = I | diag(2,0.5,4,…) | diag(3,0.7,5,…) |
   |---|---:|---:|---:|---:|
   | Van der Pol ε=1e-6, t=2 | 656 | 실패 (100,000 소진) | 실패 | 실패 |
   | Robertson t=40 | 35 | 35 | 84 | 17,994 |
   | Oregonator t=360 | 913 | 2,804 | 7,413 | 6,224 |
   | 1D 확산 n=32 | 76 | 76 | 76 | 76 |

3. 조사 246칸: 7개 문제 × rtol {1e-4, 1e-6, 1e-8} × 무해한 상수 질량 11~12종, `M y' = M f(y)` (`data/survey/*.jsonl`, `data/mass_form_survey_four_revisions.csv`). 비율은 같은 허용오차의 질량 없는 풀이 대비 시도 횟수, 예산은 200배.

   | 커밋 | ≤1.05배 | >1.5배 | >10배 | 미완주 | 총 시도 |
   |---|---:|---:|---:|---:|---:|
   | `f12b5338` | 246 | 0 | 0 | 0 | 99,786 |
   | `da25e5cd` | 230 | 13 | 8 | 3 | 985,579 |
   | `bcc65791` = `7f5ba964` | 165 | 66 | 46 | 32 | 6,664,136 |

   조밀 질량(대각 우세)과 표준 Robertson DAE(M = diag(1,1,0))는 영향 없음.
4. 원인 (`data/logs/7f5ba964.kinds2.log`): 세 문제 14개 실행에서 기록한 거부 218,214건이 전부 `solve:ComponentwiseResidualExceeded`. 임계는 1024(n+1)u (n=2에서 3.41e-13, n=3에서 4.55e-13), 거부된 잔차는 최대 8.9e-10. `coupled_schur_forward_error_certified` 구제는 `MassStore::Dense`에만 열려 있으나, 대각 질량에도 열어 본 스크래치 실험은 결과를 하나도 바꾸지 못했다(인증 자체가 통과하지 않음).
   - 해석(미검증): 부분 피벗 LU는 성분별 후방 안정이 아니므로, 행 안의 계수 크기가 크게 다른 강성 야코비안에서는 이 크기의 성분별 잔차가 정상이다. 통상 처방은 거부가 아니라 반복 정밀화(iterative refinement) 후 재검사다.
5. 호스트 데이터의 흔적: 12-15 벤치마크(`20261215_adversarial_bench_rust1100`)의 `vigilode_rodas5p_mass` E3 rtol 1e-10에서 12-06 대비 기각 221 → 8,462, 인수분해 44,711 → 62,586 (`data/advbench_mass_arm_1206_vs_1215.json`). 해당 보고서는 이를 "오차 소폭 개선"으로만 기술했다.
6. H30 비용 게이트(< 1.20)의 범위: 거부가 일어나지 않는 well-scaled DAE witness 하나에서 잰 풀이당 오버헤드다. 수치는 재계산과 일치하지만(Rust 1.100.1: 1.069 / 1.139 / 1.036) 종단 비용 주장으로는 성립하지 않는다.
7. 핀 범위: `mass_dense.rs`, `rodas5p_fast.rs`, `rodas5p_fast_dense.rs`, `client_stage.rs`, `mass_fast.rs`, `rodas5p-core/src/matrix.rs`는 Epoch v3 핀 120개 밖이다. 그래서 이후 단위들이 "핀 120/120, `production_default_changed = false`"를 기록하는 동안 기본 질량 동작이 바뀌었다(`mass_dense.rs` 722 → 4,777줄).

### F2 (MINOR, 재현성) — 공유 빌드 타깃의 stale 바이너리 위험

`~/.local/bin/research-storage cargo`는 `CARGO_TARGET_DIR`를 저장소 공통 git 디렉터리와 toolchain·RUSTFLAGS로만 구분한다. cargo는 소스 수정 시각으로 신선도를 판정하므로, 같은 타깃을 쓰는 다른 커밋의 소스가 더 오래된 수정 시각을 가지면 이전 바이너리가 그대로 실행된다. 컨테이너에서 서로 다른 커밋 5개가 재컴파일 없이 같은 테스트 바이너리로 "통과"하는 것을 확인했다(이번 점검의 첫 이분 탐색, 무효 처리 후 재실행). 호스트 기록이 실제로 오염됐는지는 확인하지 않았다.

### F3 (MINOR) — 기록·설정 불일치

- 12-15 벤치마크 `RESULT.json`·`PROTOCOL_MANIFEST.json`의 `baseline_commit`/`baseline_tree`가 12-06 값(`3c7a34b1`/`0b57b946`)이고 `ENVIRONMENT.json`은 `7f5ba964`·crates 트리 `cef5ae9f`를 적는다. 매개변수화한 환경변수가 설정되지 않은 것으로 보인다.
- 같은 단위가 동결 트리 `benchmarks/adversarial_v03_exp2/orchestrator/` 3개 파일을 복사 없이 직접 수정했다(환경변수 매개변수화, 기본값 불변).
- `rust-toolchain.toml`이 `f8653d52`·`b18c53d2`에서 `stable`인데 커밋된 `CLAUDE.md`는 1.94.1 고정이라고 적는다. 호스트에는 1.94.1이 설치되어 있지 않다.

## 3. 재현된 것

- 수정 단위 `e818ff23`: `verify_run.py` 204/204, 동결 스크립트로 재계산한 VERDICT_R2(FAIL)·VERDICT_R3(PASS 11/11) 바이트 동일, freeze → 실행 순서가 커밋·푸시 기록과 맞음. AF-1(RL_N2_REG cusp1d 853 attempts, JVP 161,454), AF-2(D6 L2Coupled 619.3×/11.3× P1), 유휴 호스트 캠페인(AF-5 S8 2.977× [2.963, 3.034], RL-N13 1.62–1.83×, RL-N15 4.16×) 수치 일치 (`data/fix_unit_recheck_part1.json`, `data/quiet_campaign_recheck.json`).
- false success 수리: 무작위 거듭제곱-2 행·열 스케일링 탐침 1,314회(n ∈ {3, 8, 64, 65, 96}, 지수 범위 최대 ±980, 출력 모드 3종)에서 false success 0건, 공개 반례 18건 모두 안전 정지 (`data/probe/`).
- `f8653d52` 표적 재실행: integrators 20개 바이너리 142 통과 / 7 실패(선언된 red 6 + F1의 1건) / 5 무시, vigilode 20개 바이너리 147/147, vigilode lib 74/74, integrators `mass_dense` lib 15/15.
- Epoch v3: 소유자 승인 기록 존재, 핀 120개와 `solve.rs`는 cutover 이후 무변경, 두 J10 MAJOR 결함은 continuation 라인에서 수정됨.

## 4. 감사자 자신의 오류

- 12-07 handoff의 승격 게이트(G-MF-1..10)에 산술 범위 항목이 없었고, 12-08 점검도 n ≥ 65 false success를 놓쳤다(12-12 로컬 RC 감사가 발견).
- 12-08 수정 계획의 유휴 조건(블록 시작·끝 1분 부하 < 0.5)은 6스레드·장시간 블록에서 충족 불가능했다.
- 이번 점검의 첫 이분 탐색은 F2 현상으로 무효였고 재실행했다.

## 5. 한계

- F1은 컨테이너(rustc 1.97.0)에서만 확인했다. 호스트는 여유 공간 120 GB(정책선 250 GB 미만)이고 다른 세션의 미커밋 변경이 있어 빌드하지 않았다. 호스트 확인 명령: `7f5ba964` 이후 체크아웃에서 `cargo test --locked --offline -p rodas5p-integrators --test mass_fast_client_contracts` (예상: 5 통과, 1 실패).
- `f12b5338` 이후 integrators·vigilode 전체 스위트는 여전히 아무도 돌리지 않았다.
- 2026-12-21 진행 중인 미커밋 작업(세션 115d012e)은 점검 대상에서 뺐고 건드리지 않았다.

## 6. 소유자 결정 요청

1. SafeDefault 성분별 잔차 검사: (a) 현행 유지, (b) 거부 대신 반복 정밀화 후 재검사, (c) 허용오차 연동 임계. `da25e5cd`도 16칸이 영향을 받으므로 단순 되돌리기로는 해소되지 않는다.
2. J20-02: (1)과 "무해한 질량 오탐 거부" 회귀 게이트(이 단위의 조사 246칸을 출발점으로)가 생길 때까지 보류 권고. OQ-6 규칙상 소유자 승인 사안.
3. 공유 빌드 타깃: 증거를 만드는 실행에서 타깃 키에 소스 트리 해시를 넣을지.

## 7. 재현

- `python3 verify_audit.py` — 커밋된 데이터만으로 표의 수치를 다시 계산하고 참조 커밋·파일을 확인한다(저장소 안 어디서든 실행).
- 조사 재실행: `probes/run_survey_on_archived_revision.sh` 참고. 각 탐침(`probes/*.rs`)은 `crates/vigilode/examples/` 또는 `crates/rodas5p-integrators/tests/`에 복사해 스크래치 체크아웃에서만 실행한다.
