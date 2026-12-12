# VigilODE 0.3.0-exp.2 릴리스 후보 검토와 수치 연구 결과

2026-12-12 KST · VIGILODE-RC-AUDIT-20261212 · **BLOCK / 공식 릴리스 HOLD**

## 판정과 기준

현재 기본 경로가 유한한 입력에서 틀린 해와 성공 상태를 동시에 반환한다. 재현된 정확성 결함만으로도 배포를 보류한다. 안전 패치는 연구용 복사본에서만 실행했다. 새 버전, 태그, 기본값 수정, Epoch 재지정, wave07과 G0 승인은 없다. OQ-6에 해당하는 검토 결과는 소유자에게 보고했다. 이번 검토는 공개 코드·기존 요약·일반 회귀와 새 개발용 예제에 한정했고, VR1-B 확인 데이터와 holdout은 열거나 재생성하지 않았다.

| 구분 | 식별자와 의미 |
|---|---|
| 실제 검토 대상 | research/vigilode-epoch-v3-mass-cand-20261209, f12b5338fe144094b38b0c3e61014d5ce5b2cb57, tree 3eddba3cfd6dfa7961694d85e7f9dce91d0c98b9 |
| 코드 | crates 12d8be1a4effd4e1d1156aceeb86cab38c7a6a82, Rust 1.94.1, Cargo.lock 고정, Linux x86_64 |
| 이전 기본 경로 | e818ff23a0effd4c05c83560e1254417885a0a0f |
| Epoch v3 | 소유자 확인 대상 5fb90bcf1, 선택 코드 fee280a79, 컷오버 f12b5338f. research/epoch_v3_mass_fast_20261209/OWNER_DECISION_G_E3_1.json 및 SELECTED_EPOCH_V3_BASELINE.json |
| 선행 계보 | 3673ed966 → dc938dd74 → 3c7a34b16 → a14de2aa0 → referee 계열. 3e145bfed는 3673ed966에서 갈라진 별도 작업으로 이번 코드의 조상이 아니다. |
| 증거 | RESULT.json, PROVENANCE.json, SOURCES.sha256, controls.json, CSV, 로그, guard.patch, mass_range_regression.rs. Git 원본과 분리한 실험 코드에는 mass_dense.rs 한 파일만 바뀌었다. |

루트 RELEASE_SSOT.json과 .md는 12월 6일 완료 단위의 v2 시점을 기술한다. 그곳의 production_default_changed=false를 현 작업에 적용하면 안 된다. v3에서는 허용된 상수 질량행렬 요청의 Rodas5p::solve 기본 실행이 바뀌었다. 일반 비질량 기본 정책의 변경은 승인되지 않았다. 기존 작업 트리에서 추적된 .pyc 20개의 삭제는 사용자 상태 그대로 보존했다. 새 작업 트리는 고정 커밋의 제한 체크아웃이다.

## P0 · 정상 종료로 위장하는 표현 범위 초과

**직접 유도**. 무차원 선형 문제 $M y'=F$, 상수 $F$, $J=0$, $y(0)=0$, $h=t_{end}=2^{-16}$, $\gamma=0.21193756319429014$를 쓴다. $W=M/(h\gamma)-J$이고 첫 단계에서 $W K=F$다. $F=Mv$이면 $K=h\gamma v$, 정확해는 $y(t)=tv$다. $M,F$에 동일한 0이 아닌 스칼라를 곱하면 해는 불변이다. 두 예제는 모두 정칙 질량행렬 ODE다. 특이 DAE의 난점이나 강성이 필요한 반례가 아니다.

1. 조립 오버플로. $M=2^{1010}I$, $v=\mathbf 1$. 대각 성분은 $2^{1026}/\gamma$로 binary64 범위를 벗어난다. 원본은 $n=65,180$에서 모든 성분을 0으로 둔 채 한 번에 성공했다. 정확한 종점은 각 성분 $1.52587890625\times10^{-5}$다.
2. 소거 오버플로. $M=2^{1005}(B\oplus I)$, $B=\bigl(\begin{smallmatrix}1&1\\1&-1\end{smallmatrix}\bigr)$, $v=e_2$. $B^TB=2I$이고 전체 조건수는 $\sqrt{2}$다. $A=2^{1005}/(h\gamma)\simeq1.06027\times10^{308}$은 유한하지만 두 번째 피벗의 절댓값 $2A$는 표현 범위를 넘는다. 원본은 $K\simeq h\gamma e_1$을 냈고 $y(h)\simeq he_1$로 성공했다. 이때 정규화한 첫 단계 잔차 $(F-WK)_2/2^{1005}\simeq-2$다. 유한한 최종 벡터를 확인하는 것만으로 인자분해의 건전성을 보장할 수 없다.

**구현 검증**. crates/rodas5p-integrators/src/stage_clients/mass_dense.rs의 FaerInPlaceLu::assemble_and_factor는 조립·분해 뒤 factored=true를 설정한다. solve_in_place는 입력과 반환 벡터의 유한성을 검사한다. 무한 피벗으로 나눈 유한한 0은 그 검사를 통과한다. 작은 차원용 LU와 결과가 달라지는 경계가 64/65다. 사례별 첫 단계와 실제 facade를 모두 실행했다. RHS, M, J 모두 유한했다.

| 프로파일별 집계 | 원본 | guard.patch |
|---|---:|---:|
| 64차원 극단 입력, 두 형태 × 세 출력 | 실패 6 | 실패 6 |
| 65·180차원 극단 입력, 두 형태 × 세 출력 | 오답 성공 12 | 실패 12 |
| 정상 스케일 48건과 극단 스케일 순차 대조 6건 | 성공 54 | 성공 54 |
| 54건 최대 종점 절대오차 | 2.372e−19 | 2.372e−19 |

dev와 measurement에서 각각 소스당 72회, 총 288회다. 두 프로파일은 같은 입력을 사용했다. 독립 표본 수를 두 배로 계산하지 않는다. 대조는 α=1, 2^1004, 순차 실행은 dense+Enforce, 나머지는 endpoint, dense Off, dense WFilteredEnforce다. 순차 대조는 별도 제어 정책을 사용하므로 성능 비교에 쓰지 않는다. rtol=1e−6, atol=1e−12, 최대 8시도다. CSV의 오차는 마지막 도달 시각 기준이다. 미도달 행의 0은 종점 오차가 아니다. factor_ok와 solve_ok는 동일 문제의 독립 MassDenseLuClient 호출이며 seq 행에 반복된 값도 순차 드라이버의 내부 관측치가 아니다.

**연구 패치**. 분해 전 W, 분해 후 LU 전체와 0 피벗을 검사하고 실패를 전파한다. 재분해 실패 후 해법 호출을 거부하고 정상 재분해로 재개됨을 확인했다. 두 번의 O(n²) 스캔과 성공 시 O(1) 추가 저장을 쓴다. 정상 비용 변동은 미측정이다. 오류 시 메시지 문자열을 생성할 수 있다. 18개 극단 입력은 모두 8회 한도에 도달했으므로 이 패치는 잘못된 성공을 차단하는 후보에 한정된다. 작은 h가 W 범위를 더 악화시킬 수 있어 무조건적인 단계 축소는 복구법이 될 수 없다.

후속 복구 후보는 $(M-h\gamma J)K=h\gamma b$ 또는 등가인 2의 거듭제곱 행 스케일링이다. 실제 조립 이전에 지수 범위를 점검하고 모든 단계 및 내부 추정 RHS에 동일한 변환을 적용해야 한다. 변환 자체의 언더플로와 오버플로, 특이성, 스케일을 복원한 참잔차, 실패 후 재사용 금지까지 확인해야 한다. [DGEEQU](https://netlib.org/lapack/explore-html/d5/d8a/group__geequ_ga7238812c5c26fc2fbe8bbbc22b6ee885.html)와 [DLATRS](https://www.netlib.org/lapack/explore-html/de/d23/group__latrs_ga957043a721bf169cd8b54f3139bcdd1f.html)는 스케일링 설계의 참고 자료다. 제시한 복구법의 유효성은 미검증이다.

## P1 · 승인 증거와 성능 해석

- **G-E3-6**. research/referee_loop_20261207/epoch_v3/EPOCH_V3_OPENING_SPEC.md §6은 32셀의 상태와 카운터 비트 동일성을 요구한다. benchmarks/referee_20261207/runner/src/bin/vr1b_lineage_probe.rs는 상태를 최대 정규화 오차 하나로 줄인다. verify_epoch_v3_gates.py는 상태 대신 그 오차와 작업량 및 경로 필드를 비교하고 같은 키를 덮어쓴다. 기준 [0,0]에 대해 [1,0]과 [1,0.5]의 점수는 모두 1이다. 합성 입력으로 상태 변경·누락·중복 모두 PASS, 카운터 변경은 FAIL을 재현했다. 실제 상태 불일치 여부는 미확정이다. 기존 승인과 컷오버 기록을 변경하지 않았다.
- **G-E3-3/4**. 32개 테스트와 7개 빌드의 원 영수증은 기대 label, argv, 로그 경로·길이·SHA-256과 대조해 39건 일치했다. 반면 메모리에서 witness를 core_contracts로, vigilode all-targets를 integrators no-default로 바꿔도 종전 검증기는 둘 다 통과시켰다. 변조 증거는 없다. 원본 120개 선택 핀은 Q3(b) 계약이다. 472004029→fee280a79의 crates 변경 161경로 중 선택 밖 57경로에는 src 31개와 mass_dense.rs도 있다. 별도로 소스·빌드·계수 입력 416개를 기록했다.
- **비교군**. benchmarks/adversarial_r2/rust_runner/src/bin/af5_mass_quiet_session.rs의 seq 라벨은 Rodas5p::solve를 호출한다. 승격 후 허용 입력에서는 명시적 MassFast와 실행 경로가 겹친다. 12월 9일 QUIET_HOST_CAMPAIGN_20261209 보고서의 2.977배 [2.963, 3.034]는 e8fa0cc04의 5셀 내부 진단이다. 9-arm strict 유휴 충족은 0/9, E3 기준해 분쟁 2.72e−8은 격리 대상이다. 기존 캠페인 스크립트는 파일 유무나 행 수로 캐시를 재사용한다. 새 측정은 별도 출력·실행 파일과 일치하는 출처를 요구해야 한다.
- **비교 오차**. AF-3/run_af3_quiet_blocks.py의 max_rel_err_states는 길이가 다르면 종점만 비교하고 zip이 짧은 성분을 누락한다. 중간 NaN도 max 순서에 따라 통과한다. 합성 반례 세 가지가 모두 약 1e−6을 반환했다. 각 반복별 목표 도달, 공통 시각, 차원, 모든 유한값, 참조 일치부터 확인한다. 기존 결과가 실제로 오염됐다고 단정하지 않는다.

## 정확도와 할당량

개발용 index-1 DAE 두 쌍 $x'=-x,\;0=x^2-z$를 초기값 (1,1), (2,4)에서 t=2까지 적분했다. $x=x_0e^{-t}$, $z=x^2$다. dense, band, FD, band-FD, banded SparseJvp × 3모드 × 3허용오차 45조건, atol=rtol×1e−4. 각 조건에 기본 및 명시 경로를 원본과 패치에서 실행했다. 45/45에서 경로·카운터·반환 시각·상태 비트와 표본 점이 두 API 사이에 일치했다. 패치 전후 요약 CSV도 바이트 일치했다. DAE 전체에 대한 증명은 아니다.

| rtol | endpoint 최대 종점 오차 | Off 최대 격자 오차 | WFiltered 최대 격자 오차 | WFiltered 최대 제약 잔차 |
|---:|---:|---:|---:|---:|
| 1e−4 | 2.600e−7 | 1.880e−3 | 9.181e−5 | 9.199e−5 |
| 1e−6 | 5.290e−9 | 2.658e−4 | 1.830e−6 | 1.832e−6 |
| 1e−8 | 3.756e−11 | 8.349e−6 | 2.085e−8 | 2.085e−8 |

표는 성분 절댓값, dense는 양 끝을 포함한 129개 고정 격자점이다. rtol은 전역 절대오차 상한이 아니다. Off에서는 내부 제어가 꺼져 있다. 연속 최대오차, 고정 스텝 수렴 차수 또는 G0로 해석하지 않는다.

별도 $y'=-y^2$, $M=I$, $y_0=1$ 실험은 대각 함수를 폭 3으로 선언했다. 각 23회 Jacobian 콜백 사이의 최소 할당 횟수와 바이트를 전역 allocator에서 측정했다. dense 0회, band 2회와 $8(n^2+3n)$ B로 n=64,65,180에서 각각 34,304 / 35,360 / 263,520 B다. solve.rs의 band_as_dense와 fd.rs의 dense_from_band에서 이 크기를 설명한다. FD·SparseJvp도 동일 변환을 거치는 것은 소스로 확인했다. 이 두 경로의 할당량은 별도 측정하지 않았다.

## 검증 범위와 재현

원본은 dev의 golden 11, v3 witness 3, mass 4, unified frontend 31, v3 source 2가 통과했다. 패치 복사본에서는 기존 17개 통과, 1개 ignored, 1개 과거 AF-5 기준 비트에 의존해 필터링했다. 새 회귀 4개는 원본 4실패, 패치 4통과다. 12월 8일 FULL_SUITE_HEAD_20261208의 3,767통과·5예상 실패·167 ignored 및 14/14는 13ab5b0ac 기록이다. 현 버전의 전체 테스트, Clippy, 비용, 원 G0, r=1 MOL 3건, 공식 릴리스는 열려 있다.

제한 체크아웃에서 계수 fixture 누락과 해시 입력 Rust 파일 누락이 각각 한 번 있었다. 파일을 고정 소스에서 복원하고 검사했다. 해당 Rust 파일은 해시만 검증했고 holdout 테스트는 실행하지 않았다. 첫 최적화 대조는 공용 target에서 Cargo가 동일 바이너리를 재사용해 제외했다. 이후 독립 target 두 곳에서 fresh=false와 상이한 바이너리 SHA를 확인했다. timings는 수집하지 않았다.

저장소 루트에서 다음을 실행한다. 재생은 전체 Git 이력과 캐시된 의존성, Rust 1.94.1을 갖춘 깨끗한 연구 커밋 기준이다. replay.sh는 실제 실행한 개별 단계를 묶은 재생용 명령이다. 단일 스크립트로 처음부터 다시 구동한 결과는 별도 기록하지 않았다.

~~~bash
R=research/vigilode_release/20261212_rc_audit
sha256sum -c --quiet "$R/SOURCES.sha256"
python3 -B "$R/verify.py" | cmp - "$R/RESULT.json"
python3 -B "$R/adversarial_controls.py" | cmp - "$R/controls.json"
git apply --check "$R/guard.patch"
bash "$R/replay.sh"
~~~

verify.py는 보존 결과의 일관성 검사다. 원본 반례가 없어지면 이 스냅샷 재현 검사는 달라져야 한다. 후속 수정의 성공 여부는 mass_range_regression.rs와 별도 후보 결과로 판정한다. archive.py는 감사용 자료와 Epoch 소스 검사 복원 범위만 백업한다. 정식 배포 아카이브와 전체 Git 대체물이 아니다.
