# VIGILODE RC 결과와 production 준비 연구 · 2026-12-13 KST

**개발 후보 보존, production HOLD.** 공식 0.3.0-exp.2, Epoch, default, OQ-6, wave07, tag, 게시 상태를 변경하지 않았다. H0 융합과 예산 재정의는 선택하지 않았다. 이 연구는 원래 G0와 Mass 비용 기준을 유지한다.

## 근거

부모는 cosmosapjw-quantum/vigilode의 연구 브랜치 research/vigilode-rc-mass-cost-20261213, commit 033b0dd8c36e747c05ae2dcc43429e09ceedf8ac, tree 998d84e0461cf2a06fb52ab38e0a0470ac240fa6, crates 019aabc42ebae2f70e3399bbd61b7d4870211968. 외부 PUBLISHED_CLOSEOUT.json SHA-256 025f1803058235dfc6427312ded349decd3c62513ffce6f23347f8dfcafe7c3c, ARCHIVES 체크, 원격 ref와 선행 check.sh를 확인했다. 새 연구 packet만 추가한다. 프로그램 입력은 INPUTS.sha256, 산출물은 OUTPUTS.sha256에 열거한다.

## 부모 감사

부모의 432개 C8 원행을 다시 묶고, 원래 순서·CPU·대응 블록·비트열·카운터를 재검증했다. 새 C8 시간 측정은 수행하지 않았다.

|n|final µs|final / guard|final / extent|extent보다 빠른 블록|최악 final / extent|
|---|---:|---:|---:|---:|---:|
|64|579.630|2.21780|0.84038|12/12|0.91012|
|65|822.940|1.36960|0.88034|10/12|1.09024|
|180|7507.285|1.32135|0.96218|9/12|1.57493|

세 차원 모두 strict <1.20 미달이다. H0의 사후 초과분 43.2%는 탐색 우선순위다. n=64에서 guard 261.4 µs로 단순 환산하면 313.7 µs 미만이므로 약 266 µs를 더 줄여야 한다. 이는 대응비 게이트의 대체 통계가 아니다. residual_eta에 상쇄 등 후처리가 함께 들어가고 residual_cancel은 분리 계측되지 않았다. finite 검사가 이미 복사에 포함되는 경로와 literal 0이 기록되는 곳을 구별한다. H0와 nonfinite의 절감량을 합산할 수 없다. 64와 65의 차이는 4 KiB alias의 단독 증명이 아니다.

**MAJOR · 증거 검증 범위**. 원래 개별 C8/ORC 술어가 음수 위치, CPU 변경, 잘린 상태, NaN, 유한값 변경 후 해시 재계산, 행 순서 변경, 오라클 가족 중복, 허위 오차를 허용했다. 새 audit_parent.py가 8종을 거부한다. 기존 10개 음성 대조도 유지했다. 기존 봉인 전체를 우회한 결과나 실제 데이터가 손상됐다는 증거는 없다. 새 측정기로 이식하고 별도 reviewer가 재시험할 때까지 release evidence gate는 열지 않는다.

**수치 오라클의 한계**. $u=\operatorname{nextDown}(1/2)$, $e=2^{-1021}$이면 $ue=2^{-1022}-2^{-1075}$다. RN-even에서 최소 정규수로 올라간다. $2^{-973} 2^{-49}$와 같은 값이므로 최소 정규수까지 fast에 포함하면 slow의 거부와 다르다. 실제 Rust의 $2^{-1021}$ 하한은 이를 제외한다. $2^{51}$의 아래/위 간격은 0.25/0.5다. $(1+2^{-52})(1-2^{-52})=1-2^{-104}$도 binary64에서 1이다. slow/fast 동치는 실수 산술의 엄밀 판정과 구별해야 한다.

ORC-5의 $2^{600}2^{400}$는 유한하다. 새 probe는 $\pm2^{600}2^{500}$로 scaled fallback에 도달한다. ORC-7의 기존 off-diagonal은 EliminationMultiplierLoss에서 먼저 중단한다. 독립 probe로 post-solve까지 도달시켰다. M=diag(1,MAX), J=diag(2,0), shift=2의 다중 결함에서 뒤 행의 비유한 조립이 앞 행 ZeroPencilRow보다 우선한다. n=2,64,65,180과 두 경계 모드를 private_checks.rs에서 검사한다. 실제 solver 소스 변경은 없다.

## 하네스 실행 결과

7개 문법의 seed×axis 전체에서 G1 24, G3 96, A1 12, A2 16, ROS-IMEX 2, FrgCurrentW 2592, FrgImexPencilTx 81로 2823이다. 그중 FrgCurrentW 외 231개를 첫 sweep에서 전부 실행하지는 않았다. 후속 패널에서 G3의 current_W·within_attempt·combine none인 12개 및 G1의 restart와 exact_exit 축을 실제로 연결했다. FrgCurrentW의 두 비활성 조건을 투영하면 1440개이며 해당 패널에서 충돌은 0이었다. 이를 일반 동치로 쓰지 않는다.

G2의 binary64 raw-U를 유리수로 읽어 ±1/1000과 삭제 186개를 검사했다. 스칼라 5차까지 정확한 0 결손은 exact J와 W 모두 0개였다. 반올림 기준법도 정확한 0은 아니므로 설계 차수 기각 근거가 아니다. RDI의 scalar main만 통과한 color-balanced·embedded·dense-interior·compose-blind-spots 4개가 전체 probe에서 사라졌다. native 5개 중 finite_report 2, verifier_error 3이며 후자는 미통과로 보존했다.

**직접 반례**. 두 단계의 명시적 방법에서 첫 방법은 $a_{21}=1,b=(1/2,1/2)$, 둘째는 $a_{21}=2,b=(3/4,1/4)$다. 각각 $b^Tc=1/2$이지만 두 교차항은 1과 1/4다. 공통 stage에 단순 가산하고 $f=g=y,y_0=1$이면 $h^2$ 계수는 9/4이고 $e^{2h}$는 2다. 혼합마다 coupling 검사가 필요하다. 이 반례의 단순 가산과 아래의 동일 간격 순차 합성은 다른 연산이다.

**단계 합성**. 실제 rdi_h1/algebra.rs의 DOPRI5(D), RODAS5P(R), ARK43(A)를 동일 3분할로 합성했다. $y_0=(1,2),T=1/2$에서 27개 순서 × 4문제 × macro N=1,2,4,8,16이다. Decimal 76자리와 54자리의 독립 세분 계산 차이는 최대 9.80e-53이었다. 같은 식의 정밀도 점검이며 엄밀한 enclosure는 아니다. 모든 substep 중간점과 끝점에서 최대 성분 오차 ≤1e-7을 요구한 뒤 누적 depth, solves, peak 순으로 정렬했다.

|문제|통과한 경로|선택|N|누적 depth|표본 최대오차|
|---|---:|---|---:|---:|---:|
|noncommuting|27|DDD|2|42|9.008e-8|
|nonlinear|27|RRR|2|48|4.352e-8|
|nonnormal|27|RRR|4|96|2.143e-8|
|stiff|0|없음|–|–|–|

stiff 135건 중 마지막 점만 쓰면 46건이 오차 기준을 충족한다. RRR N=16은 최종 약 2e-15, 표본 최대 4.554e-6이다. 다양성만 쓴 첫 6개 선택은 앞 세 문제의 최선 경로를 모두 놓쳤다. 세 동종 controls를 고정하고 ADA·RDD·ARD를 더한 후 6×4×3=72건을 N=16/32/64에서 재계산했다. 겹치는 24건이 일치했다. stiff에서 RRR N=64만 6.322e-9로 통과했다. RDD는 1.140e-7로 실패했다. 64에서 미실행한 21개 경로는 미판정이다. 이 누적 깊이는 G0의 단계별 common-W 깊이와 다르다.

**선형계와 조건부 활성화**. 실제 Rodas5pMfFastWorkspace로 24차원 $y'=(-dI+sE_{12})y$ 독립 12블록을 사용했다. d=1..12, s=0 또는 16, 초기 (1,1), 표본 k/16, k=0..4다. 기준해는 $e^{-dt}(1+st,1)$이다. rtol 1e-6, atol 1e-8, h0 0.001이며 표본 최대 절대오차 1e-6을 개발 한계로 삼았다.

기본 5188, restart 교차 15636, 물리 우전처리 교차 31272로 52096개 관측이다. 계수 조합 및 대조의 반복이 포함된다. 비전처리에서는 poly_steps=0이었다. $P^{-1}_{dd}=1/(z+0.75d)$를 두고 물리 기저와 exact_exit=true를 사용하면 FrgCurrentW에서 각각 최대 162/196회가 활성화된다. 이 패널의 exact_exit=false에서는 0이다. 설정 문자열만으로 사용 여부를 판단하면 잘못된 공로가 배정된다.

**후속 실험 후보**. 두 문제에서 JVP 수를 함께 최소화한 1458개 동률 중 SHA 순으로 002a8c19885fa278c9704eef67e836e16d5e2f89a4609cd4f12e1861c5f94fed를 뽑았다. restart 16, exact_exit true, projection_dim 16, poly_degree 4, min_projection_cosine 0.1, max_basis_amplification 1000, contraction_gate 0.5, transpose_adaptive_tol false, stage_safety 0.001(비활성)이다.

|s|JVP 기본→후보|PC 적용|poly|후보 peak|초회 µs 기본→후보|두 실행의 대응 시간비|빠른 블록|
|---|---|---|---|---|---|---|---|
|0|325→313|204→227|61→140|5.409e-9|129.202→111.579|0.86059 / 0.85620|11,11 / 12|
|16|426→409|276→299|73→185|1.664e-8|164.679→136.866|0.82895 / 0.82372|11,10 / 12|

비교군은 같은 우전처리의 Frg 기본값이다. CPU 8, 3회 예열, Williams 12블록×4군×3회×2문제=288개 시간 관측을 빌드마다 수집했다. 초기화부터 통합 반환까지이고 기록·drop 등은 제외한다. 두 번째 측정에서 최악 대응비 1.2304/1.3410도 보존했다. 소형 두 문제에 사후 선정한 개발 진단이며 학습 보상이나 G0, Mass 속도 증거로 사용하지 않는다. 새 일반 최적 solver는 아직 확정되지 않았다.

## 연구와 구현의 대응

|단계|연구 내용|실행·검산 증거|
|---|---|---|
|R1/C1|부모 권위·금지 범위·범용 대조 고정|CONTRACT.md와 조각별 사전 계약의 외부 해시|
|R2/C2|기존 비용 분해의 식별 한계|audit_parent.py, AUDIT.json, 432개 행 재집계|
|R3/C3|부동소수점 경계·실수 오라클의 차이|Fraction, private_checks.rs 5개|
|R4/C4|결합 차수의 필요조건|반례와 G2 및 rdi-audit|
|R5/C5|순서 합성과 dense 결손|native.rs, 540개와 72개 후속 관측|
|R6/C6|활성 모듈의 교차 효과|FRG_CONTRACT, INTERACTION, PHYSICAL, 52096개|
|R7/C7|거짓 승인과 회귀|8개 신규 음성 대조, 공개 18개와 격리 5개 Rust|
|R8/C8|선정 후 대응 비용|DIAG_CONTRACT, DIAGNOSTIC 및 REPLAY_DIAGNOSTIC|
|R9/C9|대조군 누락의 반증과 재선정|REFINE, REFINED, 24개 중복 대조, DAG 원장 테스트|
|R10/C10|승격 거부·근거 보존·장기 인계|VALIDATION, SPACE, PLAN, MATHHARNESS, 외부 영수증|

이 표는 새 연구 단위의 추적표다. 12월 13일 부모의 4빌드 C8이나 모든 검증 게이트를 재시행했다는 뜻은 아니다. 후속 패널은 앞선 개발 관측을 보고 설계하여 각자 실행 전에 봉인했다. 최초 실험 전부를 단일 사전등록으로 소급하지 않는다.

## 재현과 한계

두 오프라인 실행의 결정적 산출물 13개는 SHA-256가 같다. 각 실행에서 Rust 8+4+6개와 별도 private 5개가 통과했다. 첫 격리 복사에서 support/a02_packet_counter_contract.rs 누락으로 exit 101이 발생해 지원 소스를 포함하고 복구했다. 원래 실패 로그를 보존했다. 원장 synthetic test 15개, 16 shard의 질문 7315개 중복·누락 검사와 연구 Rust 파일 rustfmt를 검사했다. 전체 workspace 승인 테스트 및 확인 캠페인은 실행하지 않았다.

추가 외부 반증 요청 vlg-dag-r4-1213a는 openrouter/free provider_cooldown으로 종료됐다. 응답이나 모델 귀속이 없고 유료 우회는 없다. 외부 검토 PASS로 세지 않는다. 새 독립 심사 및 승인 전 기존 HOLD를 유지한다.
