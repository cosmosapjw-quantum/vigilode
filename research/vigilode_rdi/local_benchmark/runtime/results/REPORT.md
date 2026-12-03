# VIGILODE-RDI-v1.0 독립 로컬 적대적 벤치마크 재현 및 반박 가능 평가 보고서

본 문서는 `VIGILODE-RDI-v1.0`의 동결된 후보 `RDI-K1-ARK43-TRANSPORT-FIXED-L`과 게시된 최종 결정(`research/vigilode_rdi/Z1/FINAL_DECISION.json`)을 독립 로컬 워크트리에서 코드를 직접 확인·빌드·실행하고 원시 궤적(`.json.gz`)부터 클린룸 재계산하여 반박 가능한 형태로 평가한 최종 보고서이다.

> **자기참조 금지 원칙**: 본 문서는 보고서 자체를 담게 될 커밋 SHA를 자기참조로 기재하지 않는다. 아래에 기록된 `source_commit`은 실행 시점에 바인딩된 측정 기준 정본 커밋이다.

---

## 1. 최종 결론 요약 (Executive Verdict)

| 평가 항목 | 게시된 Z1 결론 | 독립 로컬 재현 판정 | 일치 여부 |
| :--- | :--- | :--- | :---: |
| 프로덕션 API 결정 | `KEEP_EXISTING_PRODUCTION_API_BEHAVIOR` | 현행 유지 (`production_default_changed: false`) | **일치** |
| 과학적 결과 분류 | `COMPLETED_NEGATIVE_SCOPED` | 좁은 범위의 부정적 결론 확증 | **일치** |
| 후보 성격 | 기존 `ARK43` + 고정 $G(y)=Ly$ 물리적 image transport 커널 | 새 혼합 적분법 아님 (`is_new_integrator: false`) | **일치** |
| 경제성 판정 | `NO_ECONOMY_PROMOTION_ON_FROZEN_CORPORA` | 전 계층 승격 기각 (`promote: false`) | **일치** |
| 원래 `G0` 목표 | `NOT_ACHIEVED_BY_FROZEN_RDI_CANDIDATE` | 미달성 (`thresholds_widened: false`) | **일치** |
| 타이밍 권한 | `diagnostic_only_host_not_exclusively_isolated` | 비독점 경합 호스트 진단용 (`diagnostic_only`) | **일치** |

1. **결론 재현 확증**: 동결 후보 `RDI-K1-ARK43-TRANSPORT-FIXED-L`은 독립적인 전체 3,220행 calibration(`calibration_001`) 및 10,152회 paired timing replay(`replay_001`)에서 게시된 `V2`/`Z1`의 모든 과학적·경제적 결론을 재현했다.
2. **후보 정체성 보존**: 이 후보는 새로운 혼합 적분법이 아니라, 기존 `ARK43` 적분기에 선언된 불변 동차 선형 연산자 $G(y)=Ly$의 물리적 유클리드 좌표 image transport를 결합한 연구용 커널이다. `Tier::Protected`는 범용 수치해법 선택기가 아닌 계약 계층이며, 명시적 `Rodas5p` 파사드는 기존 protected `RODAS5P` 드라이버 패밀리를 그대로 유지해야 한다.
3. **승격 기각 사유**: 동일 백엔드 대조군(`reset`) 대비에서도 전체 사례가중 기하평균이 `new` `1.0449×`(4승 16패), `historical` `1.0438×`(5승 23패)로 약 `4.4%` 열세이며, 강한 네이티브 대조군 대비 최대 `425.3×`(`rodas`), `162.8×`(`sbdf3`), `99.2×`(`ark548`), `44.5×`(`dopri5`), 외부 `sundials_ark548_klu` 대비 최대 `17.3×` 열세가 발생한다.

---

## 2. 실행 식별자·소스 핀·재빌드 바이트 동치성 검증

### 2.1 실행 시점 바인딩 식별자 (`IDENTITY_CHECK.json`)

- **Worktree**: `/home/cosmosapjw/worktrees/vigilode-rdi-local-bench-20261203`
- **Branch**: `research/vigilode-rdi-local-bench-20261203`
- **Measured Source Commit / Tree**: `71f474088370cec3e75c4262ae48e2b3e6dab5c8` / `0fd6dbcf807cf885b7130110998fb55c4cf48ce3`
- **H2 Frozen Candidate Commit / Tree**: `b3522ac3fc9e72c213e883e52099519c9e662078` / `d4f3dc0f3e9df85ff8717bebbdfc5680c09b73dc`
- **Coordinator Provenance SHA**: `14cf8483dc3e0bdf907f5061ff496020455618e2`
- **원래 `G0` 권위**: commit `8985ad6299ef34ca155b693302e801f69112b8ec`의 `research/generic_vectorized_jf_v1/00_SCOPE_LOCK_KO.md` (SHA-256: `95e89f702882081e1e7b09a8ae93b42849a4d810bce19b70ece83e830db461dd`)
- **무결성 검산 결과**:
  - `RDI_SSOT.json` `30/30` 파일 SHA-256 100% 일치.
  - `H2/FROZEN_CANDIDATE.json`의 런타임 라이브러리 및 `Cargo.lock` 핀 `6/6`이 `HEAD`와 바이트 단위 일치. `crates/vigilode/examples/rdi_h2.rs`는 측정 후 테스트 전용 코드가 추가되어 동결 시점(`51106978...`)과 `HEAD`(`409f5952...`)가 다름을 명시적으로 구분·확인함.
  - 외부 fixture `20/20` 및 `research/vigilode_rdi/V2/REFERENCES.json` (`cf4c084e29496736aeb648f68958354a37b4cded529130c5aeebb7fef4d33ee7`) 100% 일치.

### 2.2 오프라인 빌드 및 재빌드 바이너리 패리티 (`REBUILT_PREFLIGHT.json`, `rebuilt_verify_001/`)

- **Rust 오프라인 빌드**: `rustc 1.94.1`, 기존 오프라인 vendor 디렉터리, `CARGO_TARGET_DIR=.../target/rdi-local-benchmark`, `-j4`, `--profile measurement` 사용 (`Cargo.lock` 무변경).
  - 단위/계약 테스트: `cargo test --profile measurement -j4 -p rodas5p-integrators --test imex_rosenbrock_contracts` **`5/5 PASS`**, `python3 -B -m unittest discover -s research/vigilode_rdi/Z1 -p 'test_prepare_local_bench.py' -v` **`9/9 PASS`**.
- **C 외부 비교군 재빌드**: `gcc -O3 -march=native -I/usr/include/suitesparse -Itools/benchmarks/imex_adversarial`로 `research/vigilode_rdi/V2/sundials_single.c`를 `target/rdi-local-benchmark/sundials_single_rebuilt`로 재빌드(`EXTERNAL_SOURCE_PINS.json` 어댑터·포함 소스 해시 일치 확인).
- **보존 정본 바이너리 대조 결과 (100% byte-identical)**:
  - Native Rust `rdi_validation`: 보존 정본 `deedef50a7f7f74d275e126cfc43646185a4ccd03f4395d2c8e7ecee5853139a` == 로컬 재빌드 `deedef50a7f7f74d275e126cfc43646185a4ccd03f4395d2c8e7ecee5853139a`.
  - External C `sundials_single`: 보존 정본 `02299c384ac74b2154bf215f54338a77a28a7719173af32ca3a57341540ea5be` == 로컬 재빌드 `02299c384ac74b2154bf215f54338a77a28a7719173af32ca3a57341540ea5be`.
- **격리 검증 (`rebuilt_verify_001`)**: 주 캠페인(`calibration_001`, `replay_001`)과 철저히 분리하여 재빌드 Rust 바이너리의 focused smoke `4/4 PASS`, 3-pair(`H01__reset__06__06`, `H08__ark43__05__00`, `IMEX-6__reset__06__06`) `--allow-rebuilt-binary` 리플레이 `108/108` 전량 `success` 및 `108/108` 궤적 해시 일치, 그리고 `IMEX-1` `sundials_ark548_klu` C 재빌드 상태 bit-identity(`C_PARITY_PROBE.json`)를 별도 확인했다.

---

## 3. 관측 의미론(Observer Semantics), Calibration 및 Coverage 독립 검증

### 3.1 적응형 관측 의미론 및 비교군 출력 정책

- **코드 및 정정 이력 직접 확인**: `crates/vigilode/examples/rdi_validation.rs`(L679-715), `crates/vigilode/examples/rdi_h2.rs`(L358-379), `research/vigilode_rdi/V2/DENSE_OBSERVER_REPAIR.json` 및 `DENSE_OBSERVER_CHECKS.json`을 직접 대조하여 `k1`/`reset`/`ark43`가 `OutputSchedule::new(vec![0.0, T])`로 endpoint-only 적분을 수행한 뒤 수용된 스텝의 cubic dense 표현에서 12개 요청 시각을 평가함을 확인했다. 정정 전 `OBSERVATION_CLIPPED` 데이터·짝·57개 inline-only 관측은 본 평가에 일절 혼입하지 않았다.
- **원시 `.json.gz` 전수 검산 (`INDEPENDENT_RECOMPUTATION.json`)**:
  - `calibration_001`의 원시 `.json.gz` **2,770개 전수** SHA-256 검증 및 압축 해제 수행 (`2,320` 네이티브 + `450` 역사적 외부 C; 신규 외부 C 450행은 `not_run_adapter`).
  - 완주된 적응형 `k1`(263행)·`reset`(263행)·`ark43`(263행) 총 **789행 전량**에서 `extra.observation.policy == "frozen H2 cubic dense evaluation after endpoint-only integration"`, `integration_output_schedule == [0.0, T]`, `interior_boundary_hits == 0`, `output_clipped_steps == 0`을 확인했다(위반 **0건**).
  - 비교군별 출력 구현 구분: `ark548`/`sbdf3`는 cubic Hermite, `rodas`는 native dense expansion, `dopri5`는 endpoint output clipping, `composite`는 선택 경로별 DOPRI dense / Current-W endpoint clipping, `sundials_*`는 C 하네스 요청 시각 출력으로 구분되며, 모든 경로가 동일한 물리적 IVP와 동일한 12점 요청 clock에서 전체 비용을 부담한다.
- **Dense 대 Endpoint 오차 분리**:
  - 오차 정의:
    $$E = \max_{t \in T_{\mathrm{requested}}} \frac{\|y(t) - y_{\mathrm{ref}}(t)\|_2}{\max(\|y_{\mathrm{ref}}(t)\|_2, 10^{-30})}$$
  - 신규 10개 케이스 요청 clock $t/T = [0, 0.037, 0.119, 0.207, 0.331, 0.419, 0.557, 0.683, 0.771, 0.863, 0.947, 1]$ 및 역사적 10개 케이스 12점 RDI clock을 `REFERENCES.json`에서 전수 검증했다(최대 시각 오차 `0.0`).
  - 완주된 `2,427`행 중 **`2,209`행(`91.0%`)**에서 내부 dense 오차가 종점($t=T$) 오차를 엄격히 초과했으며, 클린룸 재계산 오차와 `calibration_001/METRICS.jsonl` 간 최대 절대 오차는 `0.0`, `false_success`는 **0건**이다.

### 3.2 전체 3,220행 Disposition, 지원 범위, 엄격 매칭 282쌍 및 별도 Frontier

1. **전체 3,220행 Disposition (게시된 V2와 100% 동일)**:
   - Native `2,320`행: `success 2,118`, `unsupported 142`, `incomplete 60`, `not_run_budget 0`, `false_success 0`.
   - External C `900`행: `not_run_adapter 450` (`new` 코호트), `success 309`, `unsupported 135`, `timeout 6` (C 내부 3s 캡), `not_run_budget 0`.
   - 독립 계약 검증 `analyze.py checks`: `8/8 PASS`.
2. **후보 30셀 커버리지 (지원 범위 밖·미달성 분모 보존)**:
   - **`new` 코호트 (`20/30` 달성)**:
     - `TARGET_ATTAINED`: `20/30`
     - `UNSUPPORTED` (`6/30`): `H06`(시간 의존 $L(t)$) 3셀, `H10`(비선형 $G$) 3셀 — 후보 범위($G(y)=Ly$ 고정, 항등 질량/전처리기, 물리적 유클리드 좌표, $n \le 8192$) 밖이며 분모에서 제거하지 않음.
     - `TARGET_NOT_ATTAINED` (`4/30`): `H03@1e-8`, `H04@1e-8`, `H05@1e-6`, `H05@1e-8` (`H05` attempt cap 도달 포함).
   - **`historical` 코호트 (`28/30` 달성)**:
     - `TARGET_ATTAINED`: `28/30`
     - `TARGET_NOT_ATTAINED` (`2/30`): `ADV-2@1e-8`, `IMEX-6@1e-8`.
3. **엄격 매칭 (`282/282` 쌍 100% 패리티)**:
   - 시간 정보 없이 순수 오차 기준(`E+d <= target`, `d <= target/100`, `min(E-d) > 0`, `max(E+d)/min(E-d) <= 1.25`, 최대 `min(E-d)` → 최소 구간비율 → 고정 파라미터 순서)으로 독립 재선택한 결과 **`282/282` 쌍 ID 및 타깃 집합이 `calibration_001/PAIRS.json` 및 게시된 `V2/PAIRS.json`과 100% 일치**했다.
   - 궤적 해시 비교: **`273/282`쌍(모든 네이티브 + `sundials_ark548_klu` + `sundials_ark436_spgmr`)이 100% bit-identical**이며, 나머지 **`9/282`쌍은 전부 `sundials_ark548_fftw`**로서 `FFTW_MEASURE` 플랜 선택에 따른 binary64 해시 차이만 존재하고 최대 dense 오차 차이는 `< 1e-12`로 동일한 엄격 매칭을 유지했다.
4. **별도 Best-Under-Ceiling Frontier (단일 표본 시간 선택, 엄격 매칭과 분리)**:
   - **`new` 코호트**: 공동 달성 `20/30`셀 중 **K1 승리 `0/20`**, 최강 네이티브 대비 비율 중앙값 `8.327×` (게시 Z1 `8.679×`), 최소 `3.417×`, 최악 `609.654×` (최강 네이티브 분포: `dopri5 20`, `rodas 7`, `ark43 1`, `ark548 1`, `sbdf3 1`).
   - **`historical` 코호트**: 공동 달성 `28/30`셀 중 **K1 승리 `0/28`**, 최강 네이티브 대비 비율 중앙값 `19.302×` (게시 Z1 `22.441×`), 최소 `5.843×`, 최악 `363.734×` (최강 네이티브 분포: `composite 9`, `rodas 7`, `sbdf3 6`, `ark43 4`, `ark548 4`).

---

## 4. Paired Timing Replay(`10,152`회), Cold vs Warm 분리 및 Z1 대조

### 4.1 실행 무결성, 호스트 경합 및 Cold vs Warm 분리

- **타이밍 캠페인 완결성 (`replay_001`)**: 게시된 `V2/PAIRS.json`의 정확한 282쌍에 대해 `3 warmup + 15 alternating paired timed blocks × 2 roles = 10,152` 호출을 단일 스레드·CPU 0 고정으로 실행해 **`10,152/10,152` 전량 `success`**, 교대 순서 위반 `0`건, 엄격 매칭 블록 실패 `0`건, 미완성 쌍 `0`개, replacement 행 `0`개를 기록했다.
- **궤적 동치성 및 FFTW 원시 재검산**: `9,980/10,152`회(모든 네이티브·`KLU`·`SPGMR` 100% 포함)가 calibration 궤적 해시와 **bit-identical**했으며, 해시가 달랐던 **`172/10,152`회는 예외 없이 전부 `sundials_ark548_fftw`**였다. `172/172`개 원시 `.json.gz`를 전수 압축 해제·재계산한 결과 게시된 V2 calibration 오차 대비 최대 절대 차이가 `6.082e-13`에 불과했으며 전 블록이 엄격 매칭을 충족했다.
- **호스트 경합 기록 (`HOST_CONTENTION.json`)**:
  - `pre_calibration_001`: load `14.01 / 14.43 / 12.50` (`active >= 10%`: 15개 프로세스, CPU 0/12 활성 2개)
  - `post_calibration_001`: load `8.48 / 10.10 / 11.47`
  - `pre_replay_001`: load `9.40 / 9.96 / 11.26` (`active >= 10%`: 14개)
  - `post_replay_001`: load `3.65 / 3.92 / 6.67` (`active >= 10%`: 6개)
  - 비관련 연구 작업(Planck MCMC 파이썬 워커 등)을 종료하거나 affinity를 변경하지 않았으며, SMT sibling `0,12` 및 호스트 전체 비독점 조건에 따라 모든 시간 결과를 **`diagnostic_only_host_not_exclusively_isolated`**로 분류한다.
- **Cold(3 warmup) vs Warm(15 timed) 분리**:
  - 매 호출이 새로운 OS 프로세스와 백엔드/워크스페이스를 초기화하므로(setup·probe·reject·rollback·output 전 비용 포함), 3회 warmup은 실행파일 페이지 캐시와 CPU 클럭 상태만 예열한다.
  - `warmup block 0 / timed median` 비율: 후보(`k1`) 중앙값 `0.9983×` (p90 `1.1045×`, max `1.5123×`), 대조군 중앙값 `1.0003×` (p90 `1.2415×`, max `2.0690×`). Warmup 중앙 비율과 timed 중앙 비율 간 차이의 중앙값은 `1.64%`였다.
- **클린룸 계층형 Bootstrap 검산 (`10,000`회, `seed = 20261203`)**: `independent_recompute.py`의 클린룸 계산과 `replay_001/TIMING_SUMMARY.json` 간 전 20개 계층의 점추정치 및 95% CI 최대 절대 차이는 **`0.0`**이다.

### 4.2 3대 계층 20개 비교군 로컬 재현 대 게시된 Z1 대조표 (`K1 / control`, `> 1`이면 후보가 느림)

| 계층 | 코호트 | 대조군 | 커버리지 (셀/30, 케이스/10) | 로컬 사례가중 기하평균 | Z1 게시 기하평균 (상대차) | 로컬 사례중앙값의 중앙값 | 로컬 95% 계층형 CI | Z1 95% CI | 로컬 승/패 | 로컬 최악 열세 (케이스) | 로컬 최고 비율 (케이스) |
| :--- | :--- | :--- | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: |
| `same_backend` | `new` | `reset` | `20/30` (`8/10`) | `1.0449×` | `1.0485×` (`-0.34%`) | `1.0843×` | `[0.936, 1.124]` | `[0.935, 1.139]` | `4/16` | `1.380×` (`H02`) | `0.735×` (`H05`) |
| `same_backend` | `historical` | `reset` | `28/30` (`10/10`) | `1.0438×` | `1.0430×` (`+0.07%`) | `1.1107×` | `[0.925, 1.127]` | `[0.928, 1.123]` | `5/23` | `1.302×` (`IMEX-4`) | `0.621×` (`IMEX-6`) |
| `native_control` | `new` | `ark43` | `20/30` (`8/10`) | `1.9085×` | `1.8902×` (`+0.97%`) | `2.5628×` | `[0.989, 3.402]` | `[0.973, 3.345]` | `6/14` | `7.715×` (`H02`) | `0.349×` (`H08`) |
| `native_control` | `new` | `ark548` | `13/30` (`7/10`) | `2.2351×` | `2.2275×` (`+0.34%`) | `4.7892×` | `[0.886, 5.109]` | `[0.876, 5.073]` | `3/10` | `7.422×` (`H07`) | `0.342×` (`H09`) |
| `native_control` | `new` | `sbdf3` | `13/30` (`7/10`) | `0.8644×` | `0.8655×` (`-0.13%`) | `0.7900×` | `[0.511, 1.651]` | `[0.521, 1.652]` | `9/4` | `7.442×` (`H07`) | `0.271×` (`H08`) |
| `native_control` | `new` | `composite` | `13/30` (`6/10`) | `2.4259×` | `2.4502×` (`-0.99%`) | `3.1438×` | `[1.423, 4.082]` | `[1.454, 4.007]` | `5/8` | `5.183×` (`H09`) | `0.846×` (`H02`) |
| `native_control` | `new` | `rodas` | `17/30` (`7/10`) | `5.2132×` | `5.1381×` (`+1.46%`) | `7.7037×` | `[1.303, 28.910]` | `[1.304, 28.410]` | `6/11` | `425.305×` (`H05`) | `0.563×` (`H08`) |
| `native_control` | `new` | `dopri5` | `10/30` (`4/10`) | `5.9703×` | `5.7445×` (`+3.93%`) | `10.4980×` | `[1.395, 25.667]` | `[1.379, 23.822]` | `2/8` | `44.515×` (`H03`) | `0.738×` (`H07`) |
| `native_control` | `historical` | `ark43` | `28/30` (`10/10`) | `10.3593×` | `9.9353×` (`+4.27%`) | `11.1744×` | `[6.284, 18.356]` | `[6.048, 17.589]` | `0/28` | `88.929×` (`IMEX-4`) | `2.724×` (`ADV-1`) |
| `native_control` | `historical` | `ark548` | `20/30` (`10/10`) | `13.3791×` | `12.9348×` (`+3.44%`) | `14.1065×` | `[8.253, 23.073]` | `[8.083, 22.084]` | `0/20` | `99.195×` (`IMEX-4`) | `3.965×` (`ADV-1`) |
| `native_control` | `historical` | `sbdf3` | `22/30` (`10/10`) | `9.5552×` | `9.4835×` (`+0.76%`) | `11.2962×` | `[4.451, 21.503]` | `[4.355, 21.719]` | `0/22` | `162.850×` (`IMEX-4`) | `1.484×` (`ADV-1`) |
| `native_control` | `historical` | `composite` | `18/30` (`7/10`) | `2.5772×` | `2.6094×` (`-1.23%`) | `1.4807×` | `[0.899, 7.721]` | `[0.910, 7.640]` | `10/8` | `39.376×` (`IMEX-3`) | `0.314×` (`ADV-4`) |
| `native_control` | `historical` | `dopri5` | `20/30` (`9/10`) | `2.8369×` | `2.7986×` (`+1.37%`) | `1.6477×` | `[1.331, 6.398]` | `[1.300, 6.457]` | `4/16` | `34.245×` (`IMEX-3`) | `0.602×` (`IMEX-5`) |
| `native_control` | `historical` | `rodas` | `18/30` (`9/10`) | `4.8917×` | `4.7580×` (`+2.81%`) | `3.2809×` | `[1.308, 21.218]` | `[1.249, 20.898]` | `9/9` | `406.196×` (`IMEX-6`) | `0.484×` (`IMEX-2`) |
| `external` | `new` | `sundials_*` (3종) | `0/30` (`0/10`) | — | — | — | — | — | — | `not_run_adapter` | — |
| `external` | `historical` | `sundials_ark436_spgmr` | `10/30` (`5/10`) | `0.4430×` | `0.4491×` (`-1.34%`) | `0.4682×` | `[0.314, 0.621]` | `[0.318, 0.631]` | `9/1` | `1.156×` (`IMEX-6`) | `0.239×` (`ADV-4`) |
| `external` | `historical` | `sundials_ark548_fftw` | `15/30` (`6/10`) | `1.1275×` | `1.1101×` (`+1.57%`) | `1.3207×` | `[0.609, 2.078]` | `[0.610, 2.039]` | `6/9` | `6.196×` (`IMEX-4`) | `0.325×` (`ADV-3`) |
| `external` | `historical` | `sundials_ark548_klu` | `23/30` (`10/10`) | `1.6161×` | `1.6051×` (`+0.68%`) | `1.3562×` | `[0.787, 3.471]` | `[0.780, 3.448]` | `11/12` | `17.306×` (`IMEX-5`) | `0.238×` (`IMEX-2`) |

---

## 5. 국소 우세 사례(반례 균형), 체계적 열세, 한계 및 원래 `G0` 대조

1. **확인된 국소 우세 사례**:
   - 동일 백엔드(`reset`) 대비 스텝/재시도가 많은 `H05`(`0.735×`)와 `IMEX-6`(`0.621×`)에서는 transport 기반 부분공간 재사용이 실질적 이득을 제공한다.
   - 고정 선형 연산자 비중이 높은 `H08`/`H09`에서는 `ark43`(`0.349×`), `ark548`(`0.342×`), `sbdf3`(`0.271×`), `rodas`(`0.563×`) 대비 우세를 보였다.
   - 외부 비전처리 `sundials_ark436_spgmr` 대비 `historical` 5개 완주 케이스(10/30셀)에서는 `0.443×`(9승 1패)로 앞섰다.
2. **체계적 열세 및 승격 기각 근거**:
   - 동일 백엔드 `reset`과 비교해도 대다수 문제(`new` 16/20패, `historical` 23/28패)에서 transport 유지·리베이스 오버헤드가 순비용으로 작용하여 전체 기하평균 `~1.044×` 열세를 보인다.
   - 구조화된 스펙트럼/희소 직접해법이나 명시적/다단계 대조군(`ark43`, `ark548`, `sbdf3`, `rodas`, `dopri5`, `composite`, `sundials_ark548_klu`)과 비교하면 `historical`에서 `ark43`/`ark548`/`sbdf3` 대비 `0`승(전패), 최악 `425.3×`(`H05` vs `rodas`), `406.2×`(`IMEX-6` vs `rodas`), `162.8×`(`IMEX-4` vs `sbdf3`) 열세가 발생한다.
3. **원래 `G0` 미달성 (`8985ad62`, `00_SCOPE_LOCK_KO.md`)**:
   - 원래 `G0`는 protected matrix-free `RODAS5P` 대비 일반 비선형 IVP에서 필수 수렴차수 `>= 4.8`, 벽시계 속도향상 `>= 1.15×`, 수락 스텝 비율 `<= 1.2`를 요구한다. 고정 선형 $G(y)=Ly$에 한정된 4/3차 `ARK43` 커널 결과는 원래 `G0`를 대체할 수 없으며 문턱 완화도 금지된다.
4. **외부 검열·비가용 환경 및 자원 예산**:
   - 외부 C 하네스의 내부 벽시계 캡은 `3s`이고 네이티브 내부 캡은 `105s`(외부 프로세스 캡은 동일하게 `120s`, 주소공간 `8 GiB`)이므로 C의 6개 `timeout`은 검열(censoring)로 분리 해석한다.
   - `new` 코호트(`H01`~`H10`)의 C 어댑터는 미구현(`not_run_adapter` 450행)이며, 인증 경로상 Fortran/Julia 프로젝트/Diffrax 환경은 `unavailable` 상태로 자동 설치하지 않았다.
   - 단일 공유 8시간 누적 벽시계 예산(`MASTER_BUDGET.json`, 시작 `2026-12-03T15:22:04Z`, 마감 `2026-12-03T23:22:04Z`) 중 모든 빌드·검증·캠페인·재계산 16회 실행 누적 소비는 약 `2,406.4s`(`~40.1분`)이며, 잔여 시간 `23,326.7s`(`~6.48시간`)로 예산 내 완전 종료했다.

---

## 6. 남은 의무 (Remaining Obligations) 및 정확한 재실행 명령

### 6.1 남은 의무

1. **프로덕션 API 보존**: `main`/기본 솔버/`Tier::Protected`/`Rodas5p` 동작을 변경하지 않으며, `RDI-K1-ARK43-TRANSPORT-FIXED-L`은 고정 선형 $G(y)=Ly$ opt-in 연구 아카이브로만 유지한다.
2. **단독 격리 타이밍 요건**: 본 보고서의 타이밍은 비독점 호스트 기반 `diagnostic_only`이므로, 확정적(authoritative) 타이밍 승격 주장이 필요할 경우 CPU/SMT 및 호스트 단독 격리 환경에서의 별도 재측정이 선행되어야 한다.
3. **신규 코퍼스 외부 어댑터**: `H01`~`H10`에 대한 SUNDIALS C 또는 타 생태계(Fortran/Julia/Diffrax) 비교는 별도 어댑터 구현·인증 범위로 남아 있다.
4. **원격 브랜치 보존**: 별도 연구 브랜치 `research/vigilode-rdi-local-bench-20261203`에만 기록하며, `main`/릴리스/태그/타 워크트리를 변경하거나 `--force` push를 수행하지 않는다.

### 6.2 정확한 재실행 명령

```bash
set -euo pipefail
cd /home/cosmosapjw/worktrees/vigilode-rdi-local-bench-20261203
export PYTHONDONTWRITEBYTECODE=1 OPENBLAS_NUM_THREADS=1 OMP_NUM_THREADS=1 RAYON_NUM_THREADS=1
export RDI_VALIDATION_BIN=/home/cosmosapjw/vigilode-preserved/20261203-rdi-v2/rdi_validation
export RDI_SUNDIALS_BIN=/home/cosmosapjw/vigilode-preserved/20261203-rdi-v2/sundials_single
export RDI_RESULTS="$PWD/research/vigilode_rdi/local_benchmark/runtime/results"

# 1. 오프라인 측정 빌드 (Cargo.lock 무변경, -j4)
CARGO_TARGET_DIR="$PWD/target/rdi-local-benchmark" \
  tools/cargo-offline.sh --vendor-dir /home/cosmosapjw/vigilode-preserved/20261129-vr6c-scoped-delivery/extract/vigilode-scoped-rc2-offline/vendor \
  build --profile measurement -j4 -p vigilode --example rdi_validation

# 2. Focused smoke, 전체 calibration (3,220행), 게시된 PAIRS.json 전체 replay (10,152회)
# (재실행 시 기존 폴더를 덮어쓰지 말고 새 번호의 폴더 *_002 사용)
python3 -B research/vigilode_rdi/Z1/local_smoke.py \
  --binary "$RDI_VALIDATION_BIN" \
  --source-commit 71f474088370cec3e75c4262ae48e2b3e6dab5c8 \
  --output "$RDI_RESULTS/smoke_002" --core 0
python3 -B research/vigilode_rdi/V2/run.py calibrate --hours 3 --core 0 --output-dir "$RDI_RESULTS/calibration_002"
python3 -B research/vigilode_rdi/V2/external.py --hours 1 --core 0 --output-dir "$RDI_RESULTS/calibration_002"
python3 -B research/vigilode_rdi/V2/analyze.py checks --data-dir "$RDI_RESULTS/calibration_002"
python3 -B research/vigilode_rdi/V2/analyze.py calibration --data-dir "$RDI_RESULTS/calibration_002"
python3 -B research/vigilode_rdi/V2/run.py replay \
  --pairs research/vigilode_rdi/V2/PAIRS.json --hours 2 --core 0 --output-dir "$RDI_RESULTS/replay_002"
python3 -B research/vigilode_rdi/V2/analyze.py timing --data-dir "$RDI_RESULTS/replay_002"

# 3. 원시 .json.gz 클린룸 독립 재계산
python3 -B "$RDI_RESULTS/independent_recompute.py"
```
