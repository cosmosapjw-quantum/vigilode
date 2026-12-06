# Lane C Part 2: C2/C3 Dense-Row Cache 위상 분해 비용 분석 보고서

- **단위 / 날짜**: `VIGILODE-REL-BLOCKERS-20261206` / 2026-12-06 (Asia/Seoul)
- **사전 고정 계획**: [PROBE_PLAN.json](PROBE_PLAN.json) (실행 전 동결 완료)
- **원시 계측 및 입증 산출물**: [PHASE_PROBE_RESULT.json](PHASE_PROBE_RESULT.json), [raw/CAMPAIGN_RECEIPT.json](raw/CAMPAIGN_RECEIPT.json), [analyze_phase_probe.py](analyze_phase_probe.py)
- **소스 정체성 분리 (기존 캠페인 비덮어쓰기)**:
  - 기존 `20261206_frg` 48셀 원시 캠페인(`research/vigilode_release/20261206_frg/cache/raw/**`): **100% 무변경 보존**
  - 기존 `evo_wave06.rs` SHA-256: `1f9b0e0b3bd552791f6ab7acb257df7c579421d85b48105dceac839e860ba243`
  - 본 위상 분해 프로브용 `evo_wave06.rs` SHA-256: `537515771f913b748575eb452c489f984e5b70948b12bd1158fd5f2ae799fae0` (프로덕션 `integrate_sampled_into`는 컴파일 타임 상수 제네릭 `USE_ROW_CACHE=true, MEASURE_PHASES=false`로 위임되어 핫루프 분기·타이머 0건)
- **승인 및 부정 대조(Negative Control) 결과**:
  - `admission_status = ADMITTED`, 19회 단독 실행 (`62.97s`), 12셀 × 7 AB/BA 블록 × 3 reps × `K=64` 배치 + 별도 2회 `GlobalAlloc` 실행
  - **의미적 비트 일치**: 12셀 전 구간(`final_time`, `final_state`, `requested_times`, `sample_bits`, `WorkCounters`, `stats`, `max_abs_err`) 불일치 **0건**
  - **할당 확인**: 모든 12셀 양쪽 arm에서 integration/output 힙 할당 **0건**; 모든 `fresh` 셀에서 캐시 arm의 setup 힙 증가 정확히 **`+1 alloc_zeroed`, `+24n bytes`** 확인
  - **4개 부정 대조 전원 통과 (`all_negative_controls_passed = true`)**: `empty_file_rejected`, `missing_block_rejected`, `bit_mismatch_rejected`, `nonzero_integration_alloc_rejected`
  - **타이머 보정**: `Instant::now()` 쌍 중앙값 `45.06 ns` (`[42.58, 53.65] ns`), 12셀 전체에서 위상 타이머 오버헤드 비중 `0.01% ~ 1.57%` (`< 10%` 경보 기준 이내)
- **거버넌스 고지**: 본 프로브는 **비용 귀속 진단(diagnostic attribution)**이며 기본 솔버 승격이나 `G0` 달성을 주장하지 않는다.

---

## 1. 12개 셀 Uninstrumented (`K=64`) 속도비 및 위상 분해 요약

| 셀 (`cell_id`) | 역할 | 기존 `frg` `S` | 신규 `S` (`K=64`) | 블록 범위 `[min, max]` | `S>1` 블록 | 판정 | `base` (`ns/call`) | `delta` (`ns`) | `row_form` (`ns`) | `eval_load` `delta` (`ns`) | `commit` `delta` (`ns`) |
|---|---|---:|---:|---|---:|---|---:|---:|---:|---:|---:|
| **`C3_n32_m1_lift1_reuse`** | **회귀 표적 1** | `0.7946` | **`1.0194`** (`-1.90%`) | `[1.0099, 1.0545]` | 7/7 | `NOISE_OR_NEUTRAL` | `29,353` | `-512` | `+137` | `-453` | `-231` (`3.37x`) |
| **`C2_n32_m16_lift0_fresh`** | **회귀 표적 2** | `0.8491` | **`1.0301`** (`-2.93%`) | `[0.9932, 1.0829]` | 6/7 | `CACHE_WIN` | `130,747` | `-4,455` | `+132` | `-4,040` | `-3,281` (`5.18x`) |
| `C3_n32_m1_lift1_fresh` | C3 fresh 대조 | — | `1.0142` (`-1.40%`) | `[0.9745, 1.0235]` | 5/7 | `NOISE_OR_NEUTRAL` | `34,566` | `-171` | `+133` | `-417` | `-216` (`3.30x`) |
| `C3_n32_m1_lift0_reuse` | C3 lift-off 대조 | — | `1.0456` (`-4.36%`) | `[0.9956, 1.0532]` | 6/7 | `CACHE_WIN` | `14,903` | `-621` | `+131` | `-385` | `-209` (`3.86x`) |
| `C3_n32_m16_lift1_reuse` | C3 `m=16` 대조 | — | `1.0342` (`-3.30%`) | `[1.0281, 1.0545]` | 7/7 | `CACHE_WIN` | `336,787` | `-13,940` | `+134` | `-3,888` | `-3,356` (`3.82x`) |
| `C3_n512_m1_lift1_reuse` | C3 `n=512,m=1` | — | `1.0176` (`-1.73%`) | `[1.0076, 1.0318]` | 7/7 | `NOISE_OR_NEUTRAL` | `411,270` | `-9,155` | `+1,405` | `-8,164` | `-3,748` (`4.47x`) |
| `C3_n512_m16_lift1_reuse` | C3 `n=512,m=16` | — | `1.0421` (`-4.04%`) | `[1.0384, 1.0511]` | 7/7 | `CACHE_WIN` | `5,398,301` | `-204,492` | `+1,435` | `-87,761` | `-59,885` (`4.65x`) |
| `C2_n32_m16_lift0_reuse` | C2 reuse 대조 | — | `1.0453` (`-4.33%`) | `[1.0320, 1.0623]` | 7/7 | `CACHE_WIN` | `122,240` | `-5,744` | `+130` | `-4,691` | `-3,234` (`5.23x`) |
| `C2_n32_m16_lift1_fresh` | C2 lift-on 대조 | — | `1.0293` (`-2.84%`) | `[1.0123, 1.0494]` | 7/7 | `CACHE_WIN` | `356,053` | `-9,237` | `+131` | `-6,391` | `-3,376` (`3.82x`) |
| **`C2_n32_m0_lift0_fresh`** | **`m=0` Null 대조** | — | **`1.0257`** (`-2.50%`) | `[1.0030, 1.0588]` | 7/7 | `CACHE_WIN`* | `33,612` | `-634` | `0` | `-2` | `-1` |
| `C2_n512_m16_lift0_fresh` | C2 `n=512` fresh | — | `1.0391` (`-3.76%`) | `[1.0302, 1.0399]` | 7/7 | `CACHE_WIN` | `2,247,012` | `-84,386` | `+1,384` | `-70,664` | `-52,555` (`5.81x`) |
| `C2_n512_m16_lift0_reuse` | C2 `n=512` reuse | — | **`1.0483`** (`-4.60%`) | `[1.0287, 1.0606]` | 7/7 | `CACHE_WIN` | `2,134,816` | `-97,968` | `+1,356` | `-66,369` | `-52,796` (`5.84x`) |

---

## 2. 핵심 비용 귀속 발견 (4가지)

1. **기존 `20261206_frg`의 두 소형 회귀(`+25.86%`, `+17.78%`)는 `K=64` 고신호대잡음비(SNR) 동일-바이너리 프로브에서 재현되지 않았으며(`CACHE_REGRESSION = 0/12`), 원인은 두 가지로 귀속된다.**
   - 기존 `20261206_frg` 캠페인은 `K=1` 단일 스텝(`~29 µs`)을 **서로 다른 두 컴파일 바이너리(`472004029d` 대 후보)**로 비교했기 때문에 OS 스케줄링 지터와 교차-바이너리 코드 배치(code layout) 효과가 수십 % 진폭으로 작용했다.
   - **정직한 Null 대조군(`C2_n32_m0_lift0_fresh`) 공개**: `m=0`에서는 `refresh_calls = 0`, `dense_row_reads = 0`이어서 알고리즘상 캐시 경로가 전혀 실행되지 않음에도 `stage_and_replay_ns`에서 `-790 ns`(`S = 1.0257`) 차이가 관측되었다. 이는 동일 바이너리 내 두 단형화(monomorphized) 함수 간의 코드 정렬/I-cache 배치 효과만으로도 소형 `n=32`에서 약 `~2%` 진폭의 차가 발생함을 실증하며, 전체 시간비 `S`가 `1.01~1.03` 구간인 소형 셀에서는 코드 배치 효과를 알고리즘 이득으로 과장해서는 안 된다.

2. **알고리즘 고유의 Dense-Row Cache 이득은 `output_commit_ns`(Phase B)와 `consumer_eval_load_ns`(Phase A)에서 명확히 분리 관측된다.**
   - **`row_formation_ns` 고정비**: `n=32`에서 `130~137 ns`, `n=512`에서 `1,356~1,435 ns` (`~2.7~4.2 ns/component`, 전체 시간의 `0.03%~0.88%`).
   - **`setup_ns` (`fresh` `+1 alloc_zeroed`, `+24n` bytes)**: `n=32`에서 `+2~66 ns`(`0.00%~0.02%`), `n=512`에서 `+2,765 ns`(`+0.12%`).
   - **`output_commit_ns` (Phase B) 절감**: 모든 `m >= 1` 셀에서 **`3.30x ~ 5.84x` 가속**(`-70% ~ -83%` 절감; 예: `C2_n512_m16_lift0_reuse` `63,732 -> 10,921 ns`, `C3_n512_m16_lift1_reuse` `76,386 -> 16,432 ns`).
   - **`midpoint_lift_ns` 절감**: `C3_n32`에서 `-189 ~ -233 ns`, `C3_n512`에서 `-3,286 ~ -3,288 ns`로 `row_formation_ns`(`+137 ns` / `+1,435 ns`)를 이미 단독으로 상쇄한다.

3. **전체 종단간(end-to-end) 가속이 최대 `4.6%`에 그치는 진짜 지배 병목은 `dense_rows`가 아니라 Phase A의 외측 구간폭 검증(`outward_quartic_width` / `outward_quintic_width`)이다.**
   - `C3_n512_m16_lift1_reuse`에서 전체 시간 `5,398 µs` 중 **`consumer_eval_load_ns` 단독으로 `5,203 µs` (`96.4%`)**를 차지한다(`C2_n512_m16_lift0_reuse`에서도 `1,665 µs / 2,135 µs = 78.0%`).
   - 즉, `m`이 커질수록 8-stage dot-product 제거 이득(`~4 ns/row × 2mn`)보다 Phase A의 방향성 반올림(directed-rounding) `Interval` 연산 비용(`~100~310 ns/row`)이 압도적으로 커지므로, **향후 실질적 고출력 밀집 출력 가속은 `dense_rows` 추가 튜닝이 아니라 Phase A 외측 구간폭 평가 비용 구조 개선에 집중해야 한다.**

4. **기존 48셀 원시 캠페인 보존 및 정책 유지**:
   - `20261206_frg/cache/raw/**`의 불리한 조건을 포함한 원본 증거는 그대로 보존하며, 본 위상 분해 결과는 별도 소스 정체성(`53751577...`)의 진단 근거로 기록한다. `C2`/`C3` 기본값 승격이나 `G0` 판정은 수행하지 않는다.
