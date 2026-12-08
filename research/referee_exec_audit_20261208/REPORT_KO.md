# VigilODE 실행 단위 감사 2026-12-08 — 보고서

- 대상: `research/vigilode-referee-exec-20261207` @ `0aa5022f` (기준 `1767df2f`, 노드 18개). 소유자 머신에서
  별도 코딩 세션이 실행했다. 이 감사는 대상 커밋을 하나도 쓰지 않았다.
- 감사 브랜치: `research/vigilode-referee-exec-audit-20261208` (기준 `0aa5022f`)
- 거버넌스(변경 없음): `official_release = HOLD`, `original_G0_achieved = false`,
  `production_default_changed = false`, `no_wave07 = true`, `timing_authority = diagnostic_only`,
  `external_wins_substitute_for_G0 = false`
- 주장 등급: D 유도 / I 기존 기록 인용 / A 가정 / T 이번에 수치 검증 / N 부정 결과 / P 계획 / C 추측 / O 미해결
- 이 단위가 바꾼 것: 이 디렉터리, 진단 바이너리 `benchmarks/referee_20261207/runner/src/bin/cusp1d_audit.rs`와
  그 `[[bin]]` 항목(의존성 추가 없음, `Cargo.lock` 불변). 감사 대상 단위의 파일, 솔버, 테스트, 고정·동결 파일,
  ledger는 건드리지 않았다. 정정은 다음 단위가 덧붙인다.
- 기계용 파일: `AUDIT.json`(점검, 발견, 노드표), `FIX_PLAN.json`(수정 계획), `OWNER_QUESTIONS.md`,
  `CODING_AGENT_PROMPT.txt`(다음 코딩 세션용, 영문), `data/`(증거, `data/README.md`), 검증기 `verify_audit.py`

## 1. 판정

**프로덕션 솔버가 아니다. HOLD 유지.** 실행 단위는 아무것도 승격하지 않았고, 유일한 승격 게이트(RL-N11)는
FAIL이다. 새 경로는 전부 명시 요청 전용이다. [I]

실행의 무결성은 유지된다. 고정 파일 60/60, 두 단위 검증기 PASS(116, 132건), 고정 툴체인 1.94.1에서 헤드의 전체
스위트가 라벨 붙은 빨강 다섯 건과 정확히 일치하고, `#[ignore]`를 더하거나 뺀 테스트가 없으며, RL-N16 재실행과
RL-N11 판정 재계산이 커밋된 파일과 바이트 단위로 같다. [T]

주장 수준에서는 다섯 부류가 덧붙인 정정이나 재측정을 필요로 한다(항목 1, 2, 3, 5, 7: 소유자가 수정 목록으로
선택). 두 건(4, 6)은 기록만 한다. 어떤 발견도 종결 판정을 뒤집지 않는다. RL-N16 NO_DELTA, RL-N5·RL-N17(epoch
미개시), RL-N4 KILLED, RL-N11 FAIL은 그대로다. 다만 RL-N13의 kill과 RL-N15의 "kill 미발동"은 부하 평균 17–50에서
잰 측정에 기대고 있어 재측정 전까지 미해결(O)이다. [T]

## 2. 점검한 것

| # | 무엇 | 어디서 | 결과 |
|---|---|---|---|
| AC-01 | 실행 단위 검증기 `verify_run.py` | 소유자 호스트, 1.94.1 | PASS, 116건 |
| AC-02 | 심사 루프 검증기 | 소유자 호스트 | PASS, 132건 |
| AC-03 | 헤드 전체 스위트, 단위 규율(`--locked`, 빌드 2잡, 테스트 1스레드, rayon 1) | 소유자 호스트, 1.94.1, 12-08 04:01–05:57 | PASS, 빨강 다섯 건 정확히 일치: krylov 190, vigilode 874(무시 7), integrators 1,825 통과·5 실패(무시 80) |
| AC-04 | clippy `-D warnings` | 소유자 호스트 | vigilode 0, krylov 0, integrators 94 = 기존 84 + 신규 10(전부 RL-N3이 추가한 `sparse_bdf_reuse.rs`) |
| AC-05 | `cargo fmt --check` | 소유자 호스트 | `rl_n15_peer_stage_parallel_contracts.rs` 39·58행만 실패 |
| AC-06 | 대상 단위의 테스트 바이너리 23개 | 컨테이너, 1.97.0 stable | 151 통과, 0 실패, 무시 5(모두 기준 커밋부터 있던 것) |
| AC-07 | RL-N16 재실행 | 컨테이너 | `STAGE_EVAL_SUMMARY.json` 바이트 동일 |
| AC-08 | RL-N11 판정 재계산(커밋된 판정 스크립트) | 컨테이너, `verify_audit.py`가 반복 | `VERDICT.json` 바이트 동일 |
| AC-09 | RL-N2 VR1-B 요약 재계산 | `verify_audit.py` | 일치 |
| AC-10 | cusp1d(400) 파사드 실험, 다섯 arm, Recoverable 콜백 유무 | 컨테이너, `cusp1d_audit` | 항목 1 |
| AC-11 | 고정 파일 | 감사 브랜치 | 60/60 |
| AC-12 | 파사드 실패 문자열 검색(대상 단위 기록 전체) | git grep | RL-N16 파일 두 개에만 있음 |
| AC-13 | `L2Coupled` 계보 검색 | ALG01·ALG04 사전등록 문서 | 항목 2 |

1.94.1은 컨테이너에 설치되지 않아 그곳에서는 stable(1.97.0)을 썼다. 스위트·clippy·fmt 판정은 소유자 호스트의
1.94.1 결과가 기준이다.

## 3. 발견 사항

### 1. RL-N16: 등록 경로의 cusp1d 실패는 하네스의 계약 위반이다 (AF-1, MAJOR) [T]

RL-N16 기록에서 등록 경로(`RL_N2_REG`)는 cusp1d에서 2회 시도 후 "fatal callback"으로 멈췄다. 그런데 RL-N16의
파사드 arm은 `to_facade_mf`(rl_n16_stage_eval.rs:232–238)로 문제를 만들고, 그 RHS 닫힘은 출력에 NaN이 있어도
`Ok`를 돌려준다. 파사드는 `Ok`인데 출력이 유한하지 않으면 계약 위반으로 보고 종료한다(`fd.rs:100–135`). 재시도할
상태는 `CallbackError::Recoverable`로 돌려줘야 한다(`error.rs:5–30`). 드라이버 수준 arm은 적분기를 직접 부르므로
유한하지 않은 스테이지가 단순 기각으로 처리되어 통과한다.

`cusp1d_audit`으로 확인했다. 하네스를 그대로 쓰면 다섯 파사드 arm이 **모두**(기존 정책 S와 P1 포함) t = 2e-4에서
멈춘다. 등록 변형만의 문제가 아니다. 계약대로 Recoverable을 돌려주면 다섯 arm이 모두 성공한다(수락 547, 기각 306).
이때 파사드 S와 P1은 RL-N16의 드라이버 수준 S·P1 수치를 정확히 재현한다(JVP 336,478과 161,462, 시도 853).
등록 경로는 JVP 161,454(P1의 0.99995배), 기존 정책은 P1의 2.084배다.

결과: RL-N16 표의 `RL_N2_REG` cusp1d 실패와 "모든 규칙 통과 = false"는 하네스 산물이다. 등록 경로의 cusp1d
예산 소진 횟수는 아직 재지 않았다. NO_DELTA는 영향이 없다. 대상 단위 기록 전체에서 같은 실패 문자열은 RL-N16에만
있다(AC-12).

### 2. RL-N16: "L2Coupled가 모든 등록 규칙을 통과"는 절반만 잰 주장이고 기록된 계보와 어긋난다 (AF-2, MAJOR) [T/I]

잰 것: VR1-B 32/32 성공, dense twin 1.5배 초과 0, P1 3배 초과 0(최대 1.0037), 시도 1.006배; cusp1d 예산 소진
8 ≤ 11. 재지 않은 것: D6·D7·cusp1d의 오차. 기록에 D6/D7 오차 필드가 없으므로 그곳의 JVP 감소(D6 0.244배, D7
0.828배, cusp1d 0.657배, 모두 P1 대비)는 정확도에 대해 아무것도 말하지 않는다. 일량: VR1-B에서 JVP는 P1의 0.920배지만
WorkModel V2 명령어 수는 1.035배로 오히려 많다. "JVP와 Ir를 줄인다"는 cusp1d(0.575배)와 D7(0.774배)에서만 맞다.

계보: ALG01(2026-10-08, 보고 arm)은 "`L2Coupled`가 semilin64 기울기 항목과 VIG 셀의 항목 2(1.5배 twin)에서
실패"하고, 예산 20,000 사다리에서 diagpr128에 LU의 33–987배라고 기록했다. ALG04(2026-10-10)는 "`L2Coupled`가
항목 2, 3, 4에서 실패"(정확도, 예산 20,000 사다리, 견고성)라고 기록했다. RL-N16은 계보표에 L-0090/L-0093을 적었지만
그 셀은 하나도 돌리지 않았다.

결과: RL-N16-C1의 L2Coupled 절은 VR1-B와 cusp1d 예산 규칙에 대해서만 성립한다. 어느 후보도 등록 규칙을 통과하지
못한다는 점은 같으므로 NO_DELTA와 RL-N5·RL-N17 종결은 그대로다.

### 3. 무거운 부하에서 잰 시간 판정은 진단으로도 쓸 수 없다 (AF-3, MAJOR) [T]

- RL-N13(KILLED): 부하 16.86(1분)/33.14(5분). D1 12³ 1.790배, D7 n=4096 1.229배. kill은 D7 수치에 기댄다.
- RL-N15("kill 미발동"): 부하 31.17/50.51. Peer 6T/1T 원시 비율 12.76배(3.79초 대 48.42초)는 6스레드의 이상값
  6배를 넘으며, 단위 스스로 경합이라고 표시했다. 그런데 kill 판정은 등록된 6스레드 가속이 아니라 방법이 다른
  JVP당 처리량(Peer 6T 대 RODAS5P 1T, 3.39배)으로 대신했다. 같은 rtol에서 Peer 6T는 RODAS5P 1T보다 JVP 5.71배,
  벽시계 1.69배를 더 썼고, 오차도 다르다(2.24e-10 대 5.87e-8). 같은 오차라는 조건은 성립하지 않았다.
- RL-N1(수치만): 부하 17.15–27.73, Q8 기준 인용 가능 블록 0/14.

호스트는 이후 조용해졌다(12-08 03:59 부하 0.70, 09:00 1.51). 다시 잴 수 있다. RL-N13의 설명(L1에 들어가는 벡터에서
Arnoldi 반복마다 드는 장벽 비용)은 그럴듯하지만 여기서 검증하지 않았다. [C]

### 4. RL-N12: 생태계 간 비용 동등성에 이르지 못했다 (AF-4, 기록만) [I]

RL-N12의 PASS는 실행기 계약(B1–B10, D-01..D-08)에 대한 것이다. 모델 비용표는 34/34 사례를 Q7(c)의 잠정 1.25배
범위 밖으로 표시했다(예: A10 RHS 한 번에 Julia 8.59 ns, Fortran 24.3, C 28.2, Rust 41.9). Q7(c)에 따라 표시된
셀은 순위 요약에서 빠지므로, 새 실행기는 아직 생태계 간 순위 주장을 받쳐주지 못한다.

### 5. RL-N11: FAIL은 진짜이고, 확인용 코퍼스는 소진되었으며, 승인에 걸린 MAJOR 리뷰 지적이 소유자에게 돌아가지 않았다 (AF-5, MAJOR) [T/I]

판정은 바이트 단위로 재현된다. G-MF-5는 CM4b(n = 256)에서 정상 구간 하나에 할당 7회, 1,579,048바이트로 실패한다
(9개 구간 중 최대). n ≤ 64인 일곱 사례는 할당이 없다. 원인: `MassDenseLuClient::factor`가 n > 64
(`RODAS5P_FAST_SMALL_LU_MAX`)이면 인수분해마다 faer `LuFactorization`을 새로 만든다(`mass_dense.rs`, 모듈 문서에도
적혀 있다).

G-MF-4는 실행 전부터 결론이 날 수 없었다. 승인된 Q5에 따르면 허용 가능한 조용한 호스트 시간 설계가 없으면
INCONCLUSIVE이고, 시간 권한 레지스트리에는 그런 설계가 없으며, 그러면 전체 판정은 PASS가 될 수 없다. 독립 리뷰가
이를 R2-REV-03(MAJOR)으로 RL-N14에 기록한 것은 RL-N18이 게이트를 동결하기 전이다. 그런데도 게이트는 동결되었고
48셀 코퍼스가 생성·판독되었다. 이 코퍼스는 이제 확인용으로 쓸 수 없다. 참고(진단): 벽시계 중앙 가속 3.03배(95% 하한
2.75), WorkModel V2 명령어 비율 1.007. 계수 기반 일량 모델은 이 경로의 이득을 보지 못한다.

두 번째 시도에는 할당 수정, 새 코퍼스, 그리고 G-MF-4를 결정 가능하게 만드는 소유자 결정이 필요하다(OQ-1, OQ-2).
제안 규칙: 독립 리뷰의 BLOCKER·MAJOR 지적이 소유자 승인에 걸려 있으면, 보류 코퍼스를 생성하거나 읽기 전에 소유자에게
돌린다(OQ-6).

### 6. RL-N8: 1,534배 오차 감소는 차수가 낮은 연산자와의 단일 격자 비율이다 (AF-6, 기록만) [I]

고정된 FV4 연산자는 이 시험에서 차수 2.0(Y10)과 2.8(Y22)로 돌고, 새 극 횡단 연산자는 3.91–4.00이다. 1,534배는
32×64 한 격자에서의 비율이다. 이런 비율은 격자를 세분할수록 한없이 커지므로 차수 차이 이상을 말하지 않는다. 남길
진술은 차수, 그리고 같은 비용에서의 오차다.

### 7. 사소한 항목 (AF-7) [T]

- a. `cargo fmt`가 `rl_n15_peer_stage_parallel_contracts.rs` 39·58행에서 실패한다.
- b. `sparse_bdf_reuse.rs`에 새 clippy 오류 10건(needless_range_loop 5, int_plus_one 4, manual_range_contains 1).
  integrators의 기존 84건은 실행 이전부터 있던 것이다(같은 클론, 같은 툴체인, 소스 동일한 `6cbc2788`의 기록과
  (파일, 메시지) 다중집합이 일치).
- c. RL-N3-C1이 틀린 셀을 적었다. 고정된 최선 외부 arm의 벽시계 1.25배 이내는 C5 rtol 1e-6(0.931)과 C6 rtol 1e-6
  (1.052)이고, 주장에 적힌 C5 1e-8(1.2513)과 C6 1e-8(1.2503)은 1.25를 넘는다. 이 단위를 쓰다가 추가로 확인한 것:
  "같은 프로세스 RODAS5P보다 1.81–2.53배 빠르다"는 공칭 오차가 12.8–33.6배 다른(BDF 쪽이 큰) 실행끼리의
  비교이고, 외부 arm 대비 오차 비율은 기록되지 않았다(null).
- d. `METHOD_CATALOG_VERSION`이 `uc-p3-2026-12-01` 그대로다. RL-N2가 RODAS5P 경로 변형 셋(MassFast,
  SparseDirectDense, MatrixFreeColumnTestedFastKernels)을, RL-N7이 dop853 항목을 더했다. 선례(UC-P3, OD-4)는
  항목이나 경로 변형이 늘 때 버전을 올린다. 고정되지 않은 테스트 두 개가 문자열을 단언한다.
- e. 동결된 게이트가 G-MF-5의 근거로 "AGENTS.md VG1"을 인용하지만 그런 절은 없다(R2-REV-09). 동결 파일은 두고
  정정은 다른 곳에 덧붙인다.

## 4. 노드별 감사 판정

| 노드 | 실행 판정 | 감사 | 관련 |
|---|---|---|---|
| RL-N14 | PASS | 유지 | 헤드에서 스위트 재현 |
| RL-N2 | PASS | 유지 | 1, 7d |
| RL-N18 | PASS | 유지(절차 메모) | 5, 7e |
| RL-N12 | PASS | 유지(범위 메모) | 4 |
| RL-N1 | 수치만 | 측정 무효 | 3 |
| RL-N16 | PASS_NO_DELTA | 유지, 정정 필요 | 1, 2 |
| RL-N10 | PASS | 이의 없음 | — |
| RL-N11 | FAIL | 유지 | 5 |
| RL-N5 | CLOSED_NEGATIVE | 유지 | — |
| RL-N17 | CLOSED_NEGATIVE | 유지 | — |
| RL-N4 | KILLED | 유지(정확도로 kill: VR1-B 10/32가 P1의 3배 초과, 최대 437.03배) | — |
| RL-N6 | 수치만 | 이의 없음 | — |
| RL-N7 | 수치만 | 이의 없음 | 7d |
| RL-N8 | 수치만 | 유지(표현 메모) | 6 |
| RL-N9 | 수치만 | 이의 없음 | — |
| RL-N3 | 수치만 | 유지, 정정 필요 | 7b, 7c |
| RL-N13 | KILLED | 측정 무효 | 3 |
| RL-N15 | 수치만 | 측정 무효 | 3, 7a |

"이의 없음"은 기록과 계약 테스트를 대조했고 다시 돌리지는 않았다는 뜻이다.

## 5. 다음 코딩 세션

소유자 선택(2026-12-08 08:53, 원문): "이 점검 결과와 cusp1d 실험을 별도 감사 단위로 커밋하고, 다음 코딩 세션용
수정 목록(1, 2, 3, 5, 7)을 프롬프트로 정리해."

- 계획: `FIX_PLAN.json`. 순서 AF-7 → AF-1 → AF-2 → AF-5 → AF-3(AF-3은 호스트가 조용할 때). [P]
- 프롬프트: `CODING_AGENT_PROMPT.txt`. 새 단위 `research/referee_exec_fix_<YYYYMMDD>/`, 브랜치
  `research/vigilode-referee-exec-fix-<YYYYMMDD>`(이 감사 브랜치 헤드에서). 정정은 그 단위의
  `CORRECTIONS.json`에 덧붙이고, 대상 단위와 이 감사 단위의 파일은 고치지 않는다.
- 소유자 질문: `OWNER_QUESTIONS.md`의 OQ-1..OQ-6. OQ-1(G-MF-4)과 OQ-2(새 코퍼스)는 두 번째 게이트를 막는다.

## 6. 이 감사의 한계

- RL-N6, RL-N7, RL-N9, RL-N10은 기록과 계약 테스트로만 확인했고 다시 돌리지 않았다.
- 이 감사는 시간을 재지 않았다.
- cusp1d에는 참조해가 없어 실험은 오차가 아니라 횟수만 기록하며, 예산 소진 횟수도 기록하지 않는다.

## 7. 재현

```
python3 research/referee_exec_audit_20261208/verify_audit.py
cd benchmarks/referee_20261207/runner
cargo run --locked --profile measurement --bin cusp1d_audit
cargo run --locked --profile measurement --bin cusp1d_audit -- recoverable
```

전체 스위트·clippy·fmt: `data/host_audit_exec.sh`(소유자 호스트에서 쓴 그대로).
