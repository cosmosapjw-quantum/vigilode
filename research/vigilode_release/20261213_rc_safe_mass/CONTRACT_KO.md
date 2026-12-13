# VIGILODE-RC-SAFE-MASS 계약 및 사전등록 (2026-12-13 KST)

## 1. 기준 원천과 권한 범위
- 저장소: `cosmosapjw-quantum/vigilode`
- 기준 브랜치/커밋: `research/vigilode-rc-rows-20261212` @ `928f9952aba9da27ef0e41bc6ecc7fecc5fb10a8`
- 기준 tree: `1065bf902a23cdcd5eeebe9d406b3058a0df30f0`
- 기준 crates tree: `27d5ff57f72a1338cf9c6d24a042a92ef72f7066`
- 기준 부모: `330cfca17d32457ebbe360cd00d9904e9c2ac6f7`
- 외부 권위 영수증: `/home/cosmosapjw/vigilode-preserved/20261212-rc-rows/PUBLISHED_CLOSEOUT.json` (`89e13d950b6b078704cf7f4d7cbd9bfdf257acfb11cc12dce9c02ee7a8def3ea`)
- 작업 브랜치/worktree: `research/vigilode-rc-safe-mass-20261213` @ `/home/cosmosapjw/worktrees/vigilode-rc-safe-mass-20261213` (기존 사용자 worktree 및 이전 연구 권위 자료 불변)

### 금지 사항 (권한 외)
- 공식 릴리스 `0.3.0-exp.2` 태그/발행/패키지 배포 (계속 `HOLD`)
- 연구 후보의 자동 production default 승격 또는 `main` 변경
- Epoch 승인·변경 및 `SELECTED_EPOCH_V3_BASELINE.json`의 120개 고정 파일 수정
- 기존 `g3`/`h2` 및 역사적 evidence repin, 원 G0/허용오차 완화, 기존 `r=1` MOL 실패 삭제·재분류
- `wave07` 개방, 확인용 corpus 또는 holdout 생성·열람, `G-E3-6` 확인 캠페인 실행 (OQ-6 유지)
- `band_as_dense` scratch 최적화 혼입 (별도 후속 단위로 분리)

## 2. 후보 정의와 판정 분류
- **baseline `guard` (`928f9952a`)**: 비유한·0 피벗 방어만 보유. 255조건 중 정확 51, 거짓 성공 34, 중단 170.
- **Candidate A (기본 경로 최소 안전 방어)**: `MassDenseLuClient` 기본 경로(`MassSafetyMode::SafeDefault`) 및 `Workspace`/`DenseSink`의 stage RHS·W-filter 보호. 유한 오답 성공을 제거한다.
- **Candidate B (명시적 opt-in 조립 전 행별 정규화)**: `RowScalePlan`으로 `(M, F, J, F_t)` 및 차분 시간미분·FD Jacobian·보조 W-filter를 solve 동안 고정된 power-of-two 대각 $D = \operatorname{diag}(2^{-p_i})$로 일관되게 변환한다. 20비트 축소를 일반 상수로 쓰지 않으며, `Problem`의 모든 기존 설정을 보존한다.

### 상호 배타적 결과 분류
- `accurate_unscaled`: 비정규화 경로에서 목표 시각 도달, 전 성분 종점·129점 dense 오차 및 해당 제약 잔차 $\le 10^{-12}$.
- `accurate_recovery`: opt-in 정규화 경로에서 목표 시각 도달, 전 성분 종점·129점 dense 오차 및 해당 제약 잔차 $\le 10^{-12}$.
- `safe_refusal`: solver가 `Status::Success`를 발행하지 않고 명시적 실패로 중단. 복구로 채점하지 않는다.
- `setup_refusal`: 콜백 실행 전 구성 단계에서 거부 (`InvalidInput` / `MassScaleError`).
- `producer_prior_loss`: 콜백이 solver 진입 전에 이미 binary64 `0.0`으로 소실시킨 입력(`M=mu, F=fl(mu/4)=0`). 표현된 `0.0`에서 원래 값을 추정·복구하지 않는다.
- `wrong_endpoint` / `wrong_dense` (`false_success`): `Status::Success`를 반환했으나 목표 시각 미도달 또는 종점/129점 dense/제약 잔차 허용 기준 초과.

## 3. 필수 수락 기준 (실행 전 동결)
1. **C2 Red Regression**: 수정 전 `guard`에서 `mass_safe_regression`이 실제로 실패하며 원시 결과를 보존한다.
2. **Candidate A (주 행렬 85×3=255조건, 양 API `Rodas5p::solve` & `VigilODE::solve_mass_fast`)**:
   - 거짓 성공 `34 → 0` (`wrong_endpoint == 0`, `wrong_dense == 0`).
   - 기존 정확 51건 비회귀 보고, 정상 계약(`mass_range_regression`, `mass_fast_contracts`, `epoch_v3_mass_default_witness`, `default_path_golden`, `mass_dense_alloc_contracts`, `epoch_v3_source_baseline_contracts`) 100% 통과 및 hot-loop 할당 `0 req / 0 B`.
3. **Candidate B (주 행렬 85×3=255조건, 양 API)**:
   - `255/255` 목표 시각 도달, 종점 절대오차 $\le 10^{-12}$, dense 129점 전 성분 절대오차 $\le 10^{-12}$, 해당 DAE 제약 잔차 $\le 10^{-12}$, 거짓 성공 `0`.
   - 단위 대조(`unit`)와의 비트 동일 243건과 비-2거듭제곱 유효숫자(`Tiny(3)`) 비트 차이 12건을 별도 분류·검증.
4. **C6 신규 독립 개발 사례 (`ADV-01`..`ADV-12`)**:
   - 사전등록된 12개 독립 사례 전수 실행, holdout/confirmatory 미접근, 거짓 성공 `0`.
5. **C8 비용 계측**:
   - 정확성 검증 완료 후 `--profile measurement`, 단일 스레드, 균형 라틴 방진(balanced Latin-square) 교차 순서로 `unchanged_control_n64`, `guard`, `candidate_a`, `candidate_b` 비교 (`n=64, 65, 180`).
6. **실행 예산 및 환경**:
   - Rust `1.94.1`, `--locked --offline`, 단일 Cargo 소유자, `CARGO_BUILD_JOBS=4`, `RUST_TEST_THREADS=1`, `RAYON_NUM_THREADS=1`, `OPENBLAS_NUM_THREADS=1`, `OMP_NUM_THREADS=1`, `MKL_NUM_THREADS=1`.
   - 기본 build budget `600s`, probe budget `150s`, `debug` / `measurement` 프로필 분리.
