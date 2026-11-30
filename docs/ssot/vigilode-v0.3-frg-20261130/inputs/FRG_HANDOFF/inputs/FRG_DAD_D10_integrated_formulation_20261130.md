# FRG–DAD / D10
# 관측, 실현, 연결의 합성 이론

날짜: 2026-11-30, Asia/Seoul  
선행 노드: D0–D9 및 D7-P prerequisite  
선택 범위: D10 통합 정식화와 제한된 문헌 비교, 직접 증명, 정확한 유한 검산  
주요 결과의 상태: **derived / literature-supported / exact checked**

## 0. 이번 노드에서 얻은 결과

FRG는 원 체크포인트의 **Filtered Relational Geometry**라는 작업명을 유지한다. 이 문서에서 functional renormalization group을 뜻하지 않는다. 출발점은 관측의 필터, 그 관측을 실현하는 witness, 그리고 관측·동역학과 양립하는 connection이다.[U0,U1]

D10은 선행 결과를 한 표에 모으는 데서 그치지 않고 다음 네 가지를 직접 구성했다.

1. **문맥 관측의 실현 정리:** compact Hausdorff carrier에서 실제 공동 witness를 갖는 유한 관측 profile들의 inverse limit는 완전한 행동 관측 quotient와 같다. 개별 관측의 가능성만 따로 모으면 이 결론은 성립하지 않는다.
2. **형식 정밀도와 관측 quotient의 합성 정리:** 완비 DVR 위의 유한 자유 선형 동역학에서는 모든 jet 정밀도에 공통으로 유효한 유한 관측 horizon이 있다. Quotient와 reduction의 불일치는 정확히 Tor module로 주어지며, 그 전이는 유한 lag 뒤 0이 된다. 이로부터 coherent completion, additive homotopy witness completion, 그리고 sharp한 추가 관측 정밀도를 얻는다.
3. **복원 엔트로피와 최종 관측 오차의 합성 정리:** 각 복원 단계의 상대엔트로피 비용에 backward observable이 보존 관측공간에서 벗어나는 거리를 곱해 최종 오차를 제한한다. 비선형 또는 non-CP section도 허용한다. 관측이 정확히 닫히면 특정 출력은 정확하지만, 복원 entropy가 감소한다는 결론은 별도 조건을 요구한다.
4. **시간과 표현 수준의 연결 결함 정리:** 원 모형, 알고리즘 표현, 실행 표현 사이의 연결이 시간에 따라 달라져도 결함을 정확한 이중합으로 합성한다. 관측사상·초기 상태·공유 오차·guard를 함께 유지하면 D8/D9의 응용 이론과 연결된다.

새로운 보편 기하학의 완성이나 문헌적 신규성을 주장하지 않는다. 아래의 실제 정리들은 명시한 모형에서 완결된다. 일반 비선형 대수, 임의 내부 topos, 무계 관측량, 실제 프로젝트 전체의 lowering은 각각 남아 있는 다른 문제다.

## 1. 기준 자료와 통합의 범위

이번 노드에서는 원 FRG 체크포인트, DAD 마스터, D1–D9, D7-P의 현재 제공된 문서 12개를 실제로 확보하고 필요한 정리·증명을 대조했다. D9 기준 파일의 SHA-256은

`7a0b1370605044fd8c8bc4ffaa8c16fd832d9b787d9c718b095e998dccbe78ea`

이다. D9가 명시한 후속 노드가 D10 통합 정식화이며, 이 문서는 그 범위를 실행한다. 선행 문서의 모든 계산을 다시 실행하거나 과거의 검토 상태를 소급 변경하지 않는다. 읽은 문서의 정확한 파일 identity와 hash는 동봉한 검증 기록에 있다.

| 선행 노드 | 재사용한 수학적 입력 | D10에서 연결하는 지점 |
|---|---|---|
| D0/D1 | 관측 fiber, regular algebraic descent, pointwise와 algebraic closure의 구별 | 상태를 합치기 전에 어떤 구조와 미래 관측을 보존하는지 고정 |
| D2 | 공동 witness를 통한 path gluing, projected support의 ghost word | profile의 image와 실제 실행 word |
| D3 | nonflat reduction의 Tor, Smith lifting profile | 모든 미래 관측을 포함한 선형 quotient에 적용 |
| D4 | homotopy witness, path transport, `lim¹`, truncation의 한계 | additive witness tower의 실제 completion 조건 |
| D5 | operator system과 algebra, 상태 분리, 관측 fiber의 폭 | backward observable distance와 CP reconstruction의 구별 |
| D6 | relative-entropy section, BKM 응답, 실제 HTT 다섯 view | 반복 복원의 관측 오차와 물리적 자유에너지 비용 |
| D7 | normality, tightness, distribution continuity, 무계 관측량 | 형식적 compatible data와 admissible realization의 경계 |
| D7-P | word/tree realization, control, formal precision, observation code | 유한 문맥 증명과 quotient; word와 tree의 구별 유지 |
| D8 | stage residual에서 다중 출력으로의 전달, guard와 scaled norm | 최종 관측 sensitivity operator의 실제 응용 후보 |
| D9 | 실행 의미론, 공유 오차 태그, FIFO, rounding, precision frontier | 시간 의존 연결과 joint error transport |

이 표는 동치 정리가 아니다. 예를 들어 word-observable rank, rooted-tree rank, C*-positivity, homotopy coherence, information loss는 서로 다른 불변량이다.

## 2. 공통 정의: 해상도와 문맥을 함께 유지한다

유한 알파벳을 \(\Sigma\), 상태를 \(X\), 전이를 \(T_a\)라 하자. 시간순 단어 \(w=a_1\cdots a_m\)에 대해
\[
T_w=T_{a_m}\cdots T_{a_1},\qquad T_{\varnothing}=I
\tag{2.1}
\]
로 쓴다. 전이들은 가환할 필요가 없다. 해상도별 관측은
\[
q_n:X\to Y_n,\qquad q_n=r_nq_{n+1}
\tag{2.2}
\]
이다. 현재 관측만 같은 관계와 모든 미래 관측이 같은 관계를 구별한다.
\[
x\sim_\infty y
\quad\Longleftrightarrow\quad
q_n(T_wx)=q_n(T_wy)\quad\text{for every }n,w.
\tag{2.3}
\]
부분 전이는 enabledness를 관측에 포함하거나 별도 cemetery state로 totalize한다. 단순히 수치 출력이 같다는 이유로 실행 가능한 언어가 같다고 하지 않는다.

최소한의 connection은 선언한 비교사상이다. 예컨대 상태 사상 \(P\), 출력 사상 \(J\)에 대해
\[
PT_a=T'_aP,\qquad C'P=JC
\tag{2.4}
\]
를 요구한다. Approximate connection에서는 이 commuting square의 차이를 실제 결함으로 보존한다. 어떤 범주에서 사상인지도 유지한다. 선형 map이 continuous, positive, CP, algebra homomorphism 또는 higher coherent map이라는 결론은 따로 증명해야 한다.

이 관측–미래 문맥 구성은 coalgebraic behavioral equivalence에 명확한 선행 이론이 있다. Rutten의 final semantics 정리와 Kurz–Pattinson의 finite-step observations가 직접적인 비교 대상이다.[1,2] 여기서의 목표는 그 기본 아이디어를 FRG의 witness·변형·실현 조건과 구체적으로 연결하는 것이다.

## 3. T1 — 공동 witness를 보존한 compact completion

### 3.1 정리와 증명

\(X\)를 nonempty compact Hausdorff space, 모든 \(T_a\)를 연속 전이로 가정한다. \(Y_n\)은 Hausdorff이고 (2.2)의 사상들이 연속이라고 하자. 정의
\[
Q_n(x)=\bigl(q_n(T_wx)\bigr)_{|w|\le n},
\qquad \mathcal B_n=Q_n(X)
\tag{3.1}
\]
를 쓴다. \(\mathcal B_n\)은 독립적인 coordinate들의 임의 곱이 아니라 **하나의 상태가 동시에 실현하는 profile의 image**다. Word를 자르고 \(r_n\)을 각 coordinate에 적용하면 연속 surjection \(\mathcal B_{n+1}\to\mathcal B_n\)을 얻는다.

**정리 T1.** 자연사상은 homeomorphism
\[
\boxed{X/\!\sim_\infty\ \cong\ \varprojlim_n\mathcal B_n}
\tag{3.2}
\]
을 유도한다. \(\sim_\infty\)는 모든 초기 관측 \(q_n\)의 equality 안에 들어가는 가장 큰 transition-invariant equivalence다. 각 전이는 quotient와 limit에 연속적으로 내려간다.

증명은 실제 witness를 고정한다. Compatible profile \(b=(b_n)\)에 대해
\[
K_n=Q_n^{-1}(b_n)
\]
는 nonempty closed set이고 \(K_{n+1}\subseteq K_n\)이다. Compactness가 \(\bigcap_nK_n\ne\varnothing\)를 주므로 하나의 \(x\)가 모든 수준을 동시에 실현한다. 이 surjection의 kernel은 (2.3)이다. Compact quotient에서 Hausdorff inverse limit로의 continuous bijection은 homeomorphism이다.

불변성은 \(T_wT_a=T_{aw}\)에서 따른다. 반대로 관측을 보존하는 invariant equivalence는 모든 \(T_w\) 뒤에도 관측을 보존하므로 (2.3)에 포함된다. 유한 수준의 전이는 일반적으로
\[
s_{a,n}:\mathcal B_{n+1}\to\mathcal B_n,
\qquad (s_{a,n}b)_w=r_n(b_{aw})
\tag{3.3}
\]
이다. 문맥 closure가 안정화되기 전에는 같은 \(\mathcal B_n\) 위의 endomorphism이라고 가정하지 않는다. □

두 시스템 사이의 continuous intertwiner가 \(\sim_\infty\)-fiber를 보존하면 quotient connection도 연속적으로 내려가며, 연결의 합성은 내려간 map의 합성과 같다. 일반 compatible family \(h_n:\mathcal B_n\to\mathcal B'_n\)도 limit map을 주며 각 \(h_n\)이 연속이면 limit map도 연속이다. 위 정리는 각 profile에 대한 witness를 실현하지만, 그 대표들을 연속적으로 선택하거나 limit connection을 전역 연속사상 \(X\to X'\)로 lift하는 결론은 주지 않는다.

부분 전이의 totalization에 이 정리를 적용하려면 그 totalization이 연속이어야 한다. Guard가 clopen이면 충분하다. 실제 수치 임계값의 guard가 언제나 clopen인 것은 아니다.

### 3.2 두 가지 실패 원인

**비완비 carrier.** Eventually-zero binary sequence들의 공간 \(X\), 항등 전이, 앞의 \(n\)개 coordinate 관측을 택하면 \(\mathcal B_n=\{0,1\}^n\)이고 limit는 모든 binary sequence다. All-ones sequence는 모든 finite witness를 가지지만 \(X\) 안에는 witness가 없다. 이는 \(\mathbb F_2[t]\)와 \(\mathbb F_2[[t]]\)의 차이이기도 하다. 이 \(X\)는 compact가 아니다.

**공동 witness의 삭제.** D2의 네 상태 예시에서 \(T\)는 \(0\leftrightarrow2\), \(1\leftrightarrow3\)을 교환하고 \(q=(0,0,1,2)\)다. \((1,0)\), \((0,2)\)는 각각 실현되지만 \((1,0,2)\)는 실제 orbit이 아니다. 시작 관측 1은 상태 2를 강제하고, 그 orbit의 관측은 \((1,0,1)\)이다. Pair support의 composition이 실제 profile보다 큰 이유다.[U3]

유한 nonempty set tower의 limit 존재는 표준 compactness 결과다.[3] 임의 topos 내부의 mere existence, 또는 arbitrary noncompact carrier의 admissibility를 이 사실로 대체하지 않는다.

### 3.3 Pointless topology와의 정확한 관계

관측을 predicate algebra와 transition pullback으로 기술하면 점 좌표를 원시 데이터로 쓰지 않는 문법을 만들 수 있다. 그러나 FRG의 추가 내용은 predicate의 truth value뿐 아니라 그것들을 동시에 실현하는 witness와 connection을 유지하는 데 있다. Locale의 frame만 지정하면 polynomial regularity, positive state, normality, higher path coherence가 자동으로 정해지는 것은 아니다.

Type-valued observation에서는 fiber가 dependent sum과 equality/path data를 포함한다. (3.2)는 set/topological statement이며 그 fiber의 higher paths를 보존한다는 정리가 아니다. D4의 graph homotopy limit와 내부 choice 문제는 여전히 구별된다. HoTT에서 graph homotopy limit을 구성하는 원전은 [7]이고, 아래 T2의 additive witness는 그중 명시적인 작은 모형이다.

## 4. T2 — 형식 정밀도, 관측 quotient, coherent completion

### 4.1 모든 정밀도에서 공통인 유한 문맥

\(R=k[[\epsilon]]\)를 완비 DVR, \(R_n=R/(\epsilon^n)\), \(n\ge1\)이라 하자. \(V=R^d\), \(O=R^p\)는 유한 자유 모듈, \(T_a:V\to V\), \(C:V\to O\)는 \(R\)-선형이다. \(\epsilon\)은 무차원 형식 매개변수이며 IEEE rounding unit과 동일시하지 않는다. 물리 단위가 다른 성분에는 먼저 동차인 좌표·기준 척도를 선언해야 한다.

미래 관측 row module은
\[
\mathcal M_h=\sum_{|w|\le h}\operatorname{row}_R(CT_w)\subseteq V^*.
\tag{4.1}
\]
\(V^*\)가 Noetherian이므로 어떤 유한 \(h_*\)에서 안정화한다. 한 단계 \(\mathcal M_{h+1}=\mathcal M_h\)이면 이미 \(\mathcal M_hT_a\subseteq\mathcal M_h\)여서 모든 더 긴 word도 포함된다.

\(|w|\le h_*\)의 \(CT_w\)를 쌓아
\[
K:V\to W:=\bigoplus_{|w|\le h_*}O,
\quad Z=\ker K,
\quad B=V/Z\cong\operatorname{im}K
\tag{4.2}
\]
를 둔다. \(Z\)는 \(\ker C\) 안의 최대 공통 불변 부분모듈이다. 모든 row 생성식의 계수가 \(R\)에 있으므로 이 동일한 \(h_*\)는 모든 \(R_n\)으로 reduction한 시스템에서도 모든 미래 관측을 결정한다. 각 \(n\)에서 최소 horizon이 같다는 뜻은 아니다.

\(B\)는 유한 자유 모듈 \(W\)의 부분모듈이므로 DVR 위에서 자유다. 따라서 \(0\to Z\to V\to B\to0\)는 module sequence로 split한다. \(T_a,C\)는 \(B\)에 내려간다. 임의의 다른 surjective realization \(q:V\to U\)가 전이와 출력을 보존하면 \(\ker q\subseteq Z\), 따라서 \(U\twoheadrightarrow B\)가 유일하게 존재한다. 이것이 선언한 word 관측에 대한 최소 quotient다.

여기서 \(d\)만으로 \(h_*\)의 특정 상계를 주장하지 않는다. 일반 비선형 함수대수에서 같은 결론을 내려면 (4.1)에 해당하는 유한 생성 증명이 별도로 필요하다.

### 4.2 Quotient와 reduction의 정확한 차이

\(D=\operatorname{coker}K\), 실제 jet 관측 quotient를
\[
B_n=V_n/\ker K_n\cong\operatorname{im}K_n,
\quad K_n=K\otimes_RR_n
\tag{4.3}
\]
으로 정의한다. \(B_n\)을 \(B/\epsilon^nB\)와 미리 같다고 두지 않는다.

**정리 T2a.** 자연스러운 exact sequences
\[
0\to Z/\epsilon^nZ\to\ker K_n\to E_n\to0,
\tag{4.4}
\]
\[
\boxed{0\to E_n\to B/\epsilon^nB\to B_n\to0,
\qquad E_n=\operatorname{Tor}_1^R(D,R_n)}
\tag{4.5}
\]
가 성립한다. 따라서 관측 quotient와 reduction이 commute할 필요충분조건은 \(E_n=0\)이다.

증명. Split sequence \(0\to Z\to V\to B\to0\)는 tensor 후에도 exact하다. \(0\to B\hookrightarrow W\to D\to0\)에 tensor–Tor sequence를 적용하면, \(W\)가 자유이므로
\[
0\to\operatorname{Tor}_1(D,R_n)\to B/\epsilon^nB\to W/\epsilon^nW\to D/\epsilon^nD\to0.
\]
\(K_n\)은 \(V_n\twoheadrightarrow B/\epsilon^nB\to W_n\)의 합성이다. 마지막 map의 image가 \(B_n\)이고 kernel이 \(E_n\)이다. 그 kernel의 preimage가 \(\ker K_n\)이므로 두 식이 따른다. □

Tor exact sequence 자체는 표준 homological algebra이며 [4]에 명시되어 있다. 여기서 직접 추가한 것은 모든 미래 관측을 먼저 닫아 얻은 동역학 quotient에 그 sequence를 적용한 것이다.

\(K\)의 nonzero Smith entries를 \(\epsilon^{s_1},\ldots,\epsilon^{s_r}\), \(s_i\ge0\)라 쓰면
\[
\ell_R(E_n)=\sum_i\min(n,s_i),
\qquad
\boxed{\ell_R(B_n)=rn-\sum_i\min(n,s_i)}.
\tag{4.6}
\]
또한 \(\ell_R(\ker K_n)=(d-r)n+\sum_i\min(n,s_i)\)다. 모든 \(E_n\)의 소멸, 한 \(n\ge1\)에서의 소멸, \(D\)의 torsionfreeness, image의 saturation은 이 finite DVR 조건에서 동치다.

### 4.3 Ghost 전이는 포함사상이 아니다

각 수준에서 생긴 추가 kernel 방향을 \(E_n\)으로 기록하자. 이 방향은 완전한 형식 계수에서는 구별되는 상태가 finite precision에서 보이지 않는다는 뜻이다. 새로운 물리 상태의 존재 주장과 다르다.

**정리 T2b.** \(s_*:=\max_i s_i\), \(r=0\)이면 \(s_*=0\)으로 두면
\[
\boxed{\ell_R\operatorname{im}(E_{n+j}\to E_n)
=\sum_i\min\{n,\max(s_i-j,0)\}.}
\tag{4.7}
\]
특히 \(j\ge s_*\)에서 전이는 0이다. 따라서
\[
\lim E_n=\lim{}^1E_n=0,
\quad
\boxed{B\cong\varprojlim B_n,\qquad Z\cong\varprojlim\ker K_n.}
\tag{4.8}
\]

증명. Smith coordinate 하나에서 \(\epsilon^sx=0\)인 \(R_n\)의 원소는 \(\epsilon^{\max(n-s,0)}R_n\)이다. \(n+j\) 수준에서 이를 내려보낸 image는 \(\epsilon^{\max(n+j-s,0)}R_n\)이므로 길이가 (4.7)의 한 항이다. 직접 합을 취한다. 이 tower는 pro-zero이고 따라서 Mittag–Leffler이며 두 derived-limit 항이 0이다. (4.4)–(4.5)의 limit exact sequence와 유한 모듈의 완비성으로 (4.8)이 따른다.[5,6]

특히 \(E_n\cong D[\epsilon^n]\)으로 식별할 때 자연 전이는
\[
D[\epsilon^{n+j}]\longrightarrow D[\epsilon^n],
\qquad z\longmapsto\epsilon^jz
\tag{4.9}
\]
이다. 실제로 resolutions \([R\xrightarrow{\epsilon^{n+j}}R]\to[R\xrightarrow{\epsilon^n}R]\)에서 degree 0 map은 항등이고 degree 1 map은 \(\epsilon^j\) 곱이어야 chain map이 된다. 단순 포함으로 바꾸면 잘못된 inverse limit를 얻는다. □

\(R\)가 완비가 아니면 왼쪽의 \(B\)를 보통 \(\widehat B\)로 바꾸어야 한다. 따라서 polynomial carrier와 formal series, smooth jet와 실제 function, compatible state와 normal state를 이 정리 하나로 동일시하지 않는다.

### 4.4 Sharp한 추가 관측 정밀도

위 가정에서 모든 \(n\ge1\)에 대해
\[
\boxed{K(v-w)\in\epsilon^{n+s_*}W
\quad\Longrightarrow\quad[v-w]\in\epsilon^nB.}
\tag{4.10}
\]
반대 방향의 기본 포함은 \(\epsilon^nB\mapsto\epsilon^nW\)다. 따라서 \(s_*\)는 상태 quotient의 계수를 \(n\)차까지 구별하기 위해 충분한 추가 관측 정밀도이며, uniform nonnegative overhead로 최소다.

증명. Smith 좌표에서 \(j:B\hookrightarrow W\)는 \(b_i\mapsto\epsilon^{s_i}b_i\)다. (4.10)의 전제는 각 \(b_i\)의 valuation이 \(n+s_*-s_i\ge n\)임을 뜻한다. Sharpness는 \(s_i=s_*\)인 좌표에서 \(b_i=\epsilon^{n-1}\)을 택하면 된다. 그 관측 valuation은 \(n+s_*-1\)이므로 \(s_*\)보다 작은 모든 overhead에 대해 결론이 실패한다. \(s_*=0\)인 경우 overhead 0이 이미 최소다. \(r=0\)인 영 quotient는 별도의 자명한 경우다. □

이 결과는 형식적 정밀도 계약이다. 실제 round-to-nearest, saturation, scaling, guard의 오차는 D9와 §7의 norm/실행 모형으로 다룬다.

### 4.5 Homotopy witness와 connection의 자연성

이 절에서 모듈은 **이산 additive group**이다. 위상군의 classifying space와 혼동하지 않기 위해 Eilenberg–Mac Lane space를 \(\mathrm K(A,1)\)로 쓴다.
\[
\mathfrak F_n=\operatorname{hofib}\bigl(\mathrm K(V_n,1)\xrightarrow{K_n}\mathrm K(W_n,1)\bigr).
\tag{4.11}
\]
이것은 objects \(y\in W_n\), arrows \(y\mapsto y+K_nv\)를 가진 additive action groupoid로 모델링된다. 따라서
\[
\pi_1\mathfrak F_n=\ker K_n,
\qquad \pi_0\mathfrak F_n=D/\epsilon^nD.
\tag{4.12}
\]
\(B_n\)은 output image이고 \(\mathfrak F_n\)은 compatibility와 witness를 보존하는 groupoid이므로 서로 다른 대상이다.

**정리 T2c.** 완전한 모듈로 정의한 \(\mathfrak F\)에 대해
\[
\boxed{\mathfrak F\simeq\operatorname{holim}_n\mathfrak F_n.}
\tag{4.13}
\]
\(V_n,W_n\)의 전이는 surjective이므로 관련 \(\lim^1\)가 0이고, 완비성으로 \(\mathrm K(V,1)\simeq\operatorname{holim}\mathrm K(V_n,1)\) 및 \(W\)의 대응식이 성립한다. Homotopy limits와 homotopy fiber의 교환이 (4.13)을 준다. 또는 (4.8), kernel tower의 ML, \(D\)의 완비성과 Milnor sequence로 homotopy groups를 직접 비교한다.[6,8]

두 시스템의 connection (2.4)에 대해 공통 horizon을 선택하면
\[
K'P=(\bigoplus_wJ)K.
\]
이는 \(Z,B,B_n,E_n,\mathfrak F_n\) 사이의 map을 유도하며 exact sequences, completion 비교, 연결 합성과 양립한다. 각 수준에서 따로 선택한 isomorphism이나 같은 rank만으로 이 coherent connection이 생기지는 않는다.

이 additive 결과를 임의 내부 HoTT/topos의 choice, arbitrary higher diagrams, hypercompletion 정리로 확장하지 않는다. D4의 일반 \(\lim^1\) obstruction이 여기서 사라진 이유는 실제 finite completeness와 pro-zero 계산이다.[U5]

## 5. 하나의 형식 예시: 시간 기억과 정밀도 기억은 다르다

\(m\ge1\)에서
\[
T_a=\begin{pmatrix}1&\epsilon^m\\0&1\end{pmatrix},
\quad C=(1,0),
\quad K=\begin{pmatrix}1&0\\1&\epsilon^m\end{pmatrix}
\tag{5.1}
\]
를 택한다. \(T_a^j=I+j\epsilon^mE_{12}\)이므로 horizon은 정확히 1이다. 첫 행을 둘째 행에서 빼면 Smith entries \(1,\epsilon^m\)를 얻는다. 따라서
\[
Z=0,\quad B=R^2,\quad D=R/(\epsilon^m),
\quad B_n\cong R_n\oplus\epsilon^mR_n.
\tag{5.2}
\]
\(n\le m\)에서는 두 번째 상태가 모든 미래 관측에 완전히 보이지 않는다. \(n>m\)에서는 그중 \(n-m\)개의 계수만 보인다. 모든 finite level의 추가 kernel이 nonzero여도 그 compatible inverse limit는 0이다.

예를 들어 \(m=3\)이면 다음과 같다.

| 정밀도 \(n\) | 상태 \(V_n\) 길이 | 보이는 quotient \(B_n\) 길이 | 추가 kernel 길이 |
|---:|---:|---:|---:|
| 1 | 2 | 1 | 1 |
| 2 | 4 | 2 | 2 |
| 3 | 6 | 3 | 3 |
| 4 | 8 | 5 | 3 |
| 5 | 10 | 7 | 3 |
| 6 | 12 | 9 | 3 |

모든 \(m\)에서 generic rank는 2이고 horizon은 1이지만, 필요한 추가 관측 정밀도와 ghost 소멸 lag는 \(m\)이다. 시간 문맥의 길이와 형식 계수의 깊이를 하나의 rank로 대체할 수 없는 구체적 예다.

\(T_b=\operatorname{diag}(1,2)\)를 더하면
\[
T_aT_b-T_bT_a=\epsilon^mE_{12}\ne0
\]
이지만 동일한 row module이 invariant이므로 결과는 변하지 않는다. \(k=\mathbb Q\)에서는 두 전이가 모두 invertible이다. 이는 정리가 비가환 전이를 허용한다는 뜻이며, 전이 순서를 바꿔도 된다는 뜻은 아니다.

유한체 \(k=\mathbb F_q\)에서 uniform 상태 \(X_n\in V_n\)의 관측 fiber는 같은 크기이므로
\[
\boxed{H(X_n\mid K_nX_n)=\Big((d-r)n+\sum_i\min(n,s_i)\Big)\ln q.}
\tag{5.3}
\]
이는 nats로 측정한 정확한 algebraic indistinguishability다. Thermodynamic entropy production이라는 해석은 별도의 물리 모형을 요구한다.

## 6. T3 — 복원 엔트로피를 최종 관측 오차로 전달한다

### 6.1 관측 동역학과 reconstruction은 다른 사상이다

유한차원 \(\mathcal A_i=M_{d_i}(\mathbb C)\)의 unital self-adjoint 선형 관측공간을 \(\mathcal S_i\)라 하고, ambient matrix order를 준다. \(\mathcal S_i\)가 곱에 닫힌다는 가정은 하지 않는다. 상태 관측은
\[
q_i(\rho)=\rho|_{\mathcal S_i},\qquad q_i(\rho)(A)=\operatorname{Tr}\rho A.
\tag{6.1}
\]
Schrödinger channel \(\Phi\)가 관측 fiber를 보존할 필요충분조건은
\[
\boxed{q_{\rm in}(\rho)=q_{\rm in}(\eta)
\Rightarrow q_{\rm out}(\Phi\rho)=q_{\rm out}(\Phi\eta)
\quad\Longleftrightarrow\quad
\Phi^*(\mathcal S_{\rm out})\subseteq\mathcal S_{\rm in}.}
\tag{6.2}
\]
충분성은 trace duality다. 필요성을 보이려면 \(\Phi^*A\notin\mathcal S_{\rm in}\)인 Hermitian \(A\)를 가정한다. 유한차원 분리로 \(\mathcal S_{\rm in}\)을 annihilate하지만 \(\Phi^*A\)와 pairing이 0이 아닌 Hermitian \(e\)가 있다. \(I\in\mathcal S\)이므로 \(\operatorname{Tr}e=0\). 충분히 작은 \(\delta>0\)에서 \(I/d\pm\delta e\)는 같은 입력 관측을 갖는 density matrices지만 출력 \(A\)에서 다르다. 모순이다. □

따라서 관측 state space 위의 affine map, 그리고 관측 operator systems 사이의 UCP restriction은 존재한다. Full matrix state space로 되돌리는 CP section의 존재까지 얻은 것은 아니다.

Faithful prior \(\sigma_i>0\)에 대해 D6의 relative-entropy section
\[
P_i(\rho)=\arg\min_{\eta:q_i(\eta)=q_i(\rho)}D(\eta\Vert\sigma_i)
\tag{6.3}
\]
를 사용할 수 있다. D6의 유한차원 증명은 모든 feasible fiber에서 유일성과 maximal support를 주므로 \(D(\rho\Vert P_i\rho)<\infty\)다.[U7] 아래 합성 정리 자체에는 MaxEnt가 필수는 아니며, moment를 보존하는 임의 section을 사용할 수 있다. 그때 상대엔트로피는 무한일 수도 있다.

같은 \(\mathcal S\)와 같은 section \(P\)에서 (6.2)가 성립하면
\[
P\Phi_aP=P\Phi_a.
\tag{6.4}
\]
두 인수의 관측이 같은 fiber에 속하기 때문이다. 따라서 \(P\Phi_{a_m}\cdots\Phi_{a_1}\rho\)는 매 단계 section을 적용한 quotient dynamics와 같다. 이것은 word composition의 정확성이고 entropy contraction과는 다른 결론이다.

### 6.2 정확한 signed-defect 식과 관측별 상계

실제 channel chain과 복원 chain을
\[
\rho_i=\Phi_i\rho_{i-1},\qquad
r_0=P_0\rho_0,\qquad r_i=P_i(\Phi_i r_{i-1})
\tag{6.5}
\]
로 둔다. 각 \(P_i\)는 \(\mathcal S_i\)-moment를 보존한다. 국소 결함과 비용은
\[
e_0=\rho_0-r_0,\quad D_0=D(\rho_0\Vert r_0),
\]
\[
e_i=\Phi_i r_{i-1}-r_i,\quad
D_i=D(\Phi_i r_{i-1}\Vert r_i),\qquad i\ge1.
\tag{6.6}
\]
모든 로그는 자연로그다. 최종 Hermitian observable \(A\)를 실제 channel로 뒤로 당긴다.
\[
A_N=A,\qquad A_i=\Phi_{i+1}^*\cdots\Phi_N^*A.
\tag{6.7}
\]

**정리 T3.**
\[
\boxed{\left|\operatorname{Tr}A(\rho_N-r_N)\right|
\le\sum_{i=0}^N
\operatorname{dist}_{\|\cdot\|_\infty}(A_i,\mathcal S_{i,\rm sa})
\min\{2,\sqrt{2D_i}\}.}
\tag{6.8}
\]
\(D_i=+\infty\)이면 최소값을 2로 읽는다. \(A_i\in\mathcal S_i\)인 항은 entropy와 무관하게 0이다.

증명. 상태 차이는 정확히
\[
\rho_i-r_i=\Phi_i(\rho_{i-1}-r_{i-1})+e_i
\]
이므로
\[
\rho_N-r_N
=\Phi_N\cdots\Phi_1e_0+
\sum_{i=1}^N\Phi_N\cdots\Phi_{i+1}e_i.
\tag{6.9}
\]
\(e_i\)는 trace-zero Hermitian이고 moment preservation에 의해 \(\operatorname{Tr}e_iB=0\) for \(B\in\mathcal S_i\). 따라서
\[
|\operatorname{Tr}e_iA_i|
\le\|e_i\|_1\inf_{B\in\mathcal S_{i,\rm sa}}\|A_i-B\|_\infty.
\tag{6.10}
\]
두 상태의 차이이므로 \(\|e_i\|_1\le2\), 자연로그 convention의 quantum Pinsker로 \(\|e_i\|_1\le\sqrt{2D_i}\)다.[9] (6.9)에 trace를 취하고 합하면 (6.8)이다. □

이 증명은 nonlinear section을 상태 차이에 적용하지 않는다. 실제 linear channels만 결함을 전파하고, section은 국소 결함의 발생점을 정의한다. Section의 Lipschitz continuity나 CP, 시간방향 entropy telescoping을 가정하지 않는다.

특히
\[
A\in\mathcal S_N,\qquad
\Phi_i^*\mathcal S_i\subseteq\mathcal S_{i-1}
\tag{6.11}
\]
이면 모든 거리 항이 0이므로 최종 \(A\) 기대값은 정확하다. 또 \(I\in\mathcal S_i\)이므로 거리는 \(\operatorname{osc}(A_i)/2\) 이하이며, 일반 trace-norm bound보다 관측별로 더 작아질 수 있다. Positive trace-preserving map의 trace-norm contraction은 [10]의 표준 결과다.

\(D_i\)는 실제 pre-reconstruction 상태와 section이 정해진 뒤의 값이다. 관측자료만으로 이 비용을 항상 계산할 수 있다는 결론은 없다. 실제 인증에는 \(D_i\)의 별도 상계나 정보가 필요하다.

### 6.3 관측은 정확하지만 복원 entropy는 증가하는 qubit

Pauli matrices \(X,Y,Z\), \(a=3/5,b=4/5\)를 쓰고
\[
K_0=\frac1{\sqrt{10}}\begin{pmatrix}3&0\\1&0\end{pmatrix},
\quad K_1=\frac1{\sqrt{10}}\begin{pmatrix}0&-1\\0&3\end{pmatrix},
\quad\Phi(\rho)=\sum_jK_j\rho K_j^\dagger
\tag{6.12}
\]
를 택한다. \(\sum K_j^\dagger K_j=I=\sum K_jK_j^\dagger\)이므로 CPTP이고 unital이다. \(Z\)를 측정한 뒤 Bloch vector \(\pm(a,0,b)\)의 pure state를 준비하는 채널이다.
\[
\Phi^*Z=bZ,\qquad\Phi^*X=aZ,\qquad\Phi^*Y=0.
\tag{6.13}
\]
\(\mathcal S=\operatorname{span}\{I,Z\}\)는 정확히 닫히며 \(\sigma=I/2\)도 stationary다. 이 prior의 section \(P\)는 \(Z\)-dephasing이다. 그러나 \(\rho_0=|0\rangle\langle0|\)에서
\[
D(\rho_0\Vert P\rho_0)=0,
\quad \Phi\rho_0=\begin{pmatrix}9/10&3/10\\3/10&1/10\end{pmatrix},
\]
\[
\boxed{D(\Phi\rho_0\Vert P\Phi\rho_0)=h_2(9/10)>0},
\quad h_2(p)=-p\ln p-(1-p)\ln(1-p).
\tag{6.14}
\]
관측 closure와 stationary prior만으로 복원 entropy의 contraction은 나오지 않는다. 추가로 \(P\Phi=\Phi P\)를 가정하면 DPI에 의해
\[
D(\Phi\rho\Vert P\Phi\rho)
=D(\Phi\rho\Vert\Phi P\rho)
\le D(\rho\Vert P\rho)
\tag{6.15}
\]
가 성립한다.[9] 이는 충분조건이다.

반복하면
\[
\rho_n=\tfrac12[I+b^{n-1}(aX+bZ)],
\qquad r_n=\tfrac12(I+b^nZ),
\]
\[
\Delta\langle Z\rangle_n=0,
\qquad\Delta\langle X\rangle_n=ab^{n-1}.
\tag{6.16}
\]
국소 entropy 비용은
\[
D_i=h_2((1+b^i)/2)-h_2((1+b^{i-1})/2),
\quad h_2(1)=0.
\tag{6.17}
\]
최종 \(X\)의 이전 backward observables는 모두 \(Z\)-공간에 있으므로 (6.8)에는 마지막 결함만 남는다. 최종 \(Z\)에는 모든 항이 0이다. 동일한 복원 chain이라도 보호할 출력에 따라 정확성이 달라진다.

### 6.4 Positive section이 CP section은 아니다

D6의 예시 \(\mathcal T=\operatorname{span}\{I,X,Z\}\)를 재사용한다. Uniform-prior MaxEnt section은
\[
P_{\mathcal T}(\rho)=\tfrac12(\rho+\rho^{\mathsf T})
\tag{6.18}
\]
이며 single-qubit state에는 positive다. 그러나 normalized Choi spectrum은
\[
\{3/4,1/4,1/4,-1/4\}
\tag{6.19}
\]
여서 CP가 아니다. \(X,Z\) 관측을 보존하면서 이 fiber를 모두 collapse하는 다른 CPTP map도 없다. 그 UCP adjoint가 두 unitary \(X,Z\)를 고정하면 Schwarz equality로 둘 다 multiplicative domain에 속한다. 따라서 \(XZ=-iY\)도 고정해 전체 \(M_2\)에서 항등이 되어야 하므로 \(\pm Y\) 상태를 같은 fiber로 보내지 못한다.

이것은 선언한 qubit observation system의 구체적 판별이다. 일반적인 양자기초론의 불가능성 주장이나 arbitrary contextual model의 분류로 확대하지 않는다. 특히 관측 operator system의 exact dynamics와 ambient CPTP reconstruction은 서로 다른 요구조건이다.

## 7. T4 — 시간과 표현 수준을 함께 합성하는 connection

### 7.1 비가환 이중합

표현 수준 \(i=0,\ldots,L\), 시간 \(t=0,\ldots,T\)에 대해 서로 다른 차원도 허용하는 typed maps
\[
A_{i,t}:V_{i,t}\to V_{i,t+1},
\qquad W_{i,t}:V_{i,t}\to V_{i+1,t}
\tag{7.1}
\]
를 둔다. 유한차원 선형공간에서 시작하며, 무계 연산자라면 합성의 domain을 별도로 증명해야 한다. 표기는
\[
\Phi_i(b,a)=A_{i,b-1}\cdots A_{i,a},
\quad W_{b:a,t}=W_{b-1,t}\cdots W_{a,t},
\quad P_t=W_{L:0,t}
\tag{7.2}
\]
이다. Empty product는 해당 공간의 항등이다. 한 칸의 결함은
\[
E_{i,t}=W_{i,t+1}A_{i,t}-A_{i+1,t}W_{i,t}.
\tag{7.3}
\]
\(W_{i,t+1}\)와 \(W_{i,t}\)를 구별해야 움직이는 좌표계나 실행 configuration 변경을 기술할 수 있다.

**정리 T4.**
\[
\boxed{P_T\Phi_0(T,0)-\Phi_L(T,0)P_0
=\sum_{t=0}^{T-1}\sum_{i=0}^{L-1}
\Phi_L(T,t+1)W_{L:i+1,t+1}E_{i,t}
W_{i:0,t}\Phi_0(t,0).}
\tag{7.4}
\]
역행렬이나 가환성을 가정하지 않는다.

증명. 시간 하나에서 먼저 수준을 따라 전개하면
\[
P_{t+1}A_{0,t}-A_{L,t}P_t
=\sum_iW_{L:i+1,t+1}E_{i,t}W_{i:0,t}.
\tag{7.5}
\]
각 \(E_{i,t}\)를 넣으면 인접한 음·양 항이 취소되고 양 끝 항만 남는다. 다음으로 시간축을 telescope하면
\[
P_T\Phi_0-\Phi_LP_0
=\sum_t\Phi_L(T,t+1)
(P_{t+1}A_{0,t}-A_{L,t}P_t)\Phi_0(t,0).
\]
(7.5)를 대입하면 (7.4)다. □

반대로 수준마다 전체 시간 결함을 먼저 합하면
\[
\sum_i\sum_t W_{L:i+1,T}\Phi_{i+1}(T,t+1)E_{i,t}
\Phi_i(t,0)W_{i:0,0}
\tag{7.6}
\]
를 얻고 전체 합은 같다. 두 표현의 개별 항을 같다고 하거나 행렬 순서를 바꾸지 않는다.

### 7.2 원래 출력과 초기 상태의 결함도 포함한다

원래 source 출력이 \(C_{0,T}\), target 출력이 \(C_T\), target 초기 상태가
\(z_0=P_0x_0+\eta_0\)라고 하자. 실제 비교는
\[
\begin{aligned}
\Delta y={}&C_{0,T}\Phi_0(T,0)x_0-C_T\Phi_L(T,0)z_0\\
={}&(C_{0,T}-C_TP_T)\Phi_0(T,0)x_0\\
&+C_T[P_T\Phi_0(T,0)-\Phi_L(T,0)P_0]x_0
-C_T\Phi_L(T,0)\eta_0.
\end{aligned}
\tag{7.7}
\]
따라서 (7.4)만으로 보호되는 것은 mapped source output \(C_TP_T\)다. 원래 출력과 같다고 하려면 \(C_{0,T}=C_TP_T\)를 요구하거나 첫 항을 유지해야 한다. 초기 상태 불일치도 마지막 항으로 남는다.

정확 검산용 3수준×3시간, 비가환 \(2\times2\) 유리수 fixture에서
\[
P_3\Phi_0(3,0)-\Phi_2(3,0)P_0
=\begin{pmatrix}15/8&3\\3/4&3/8\end{pmatrix}.
\tag{7.8}
\]
\(C=\begin{pmatrix}1&-1\\2&1\end{pmatrix}\), \(x=(2,-1)^\mathsf T\)이면 출력 결함은 \((-3/8,21/8)^\mathsf T\)이다. 모든 행렬과 두 이중합의 계산은 exact-check script/JSON에 있다. 별도의 readout 및 초기 결함을 넣은 (7.7)도 확인했다.

### 7.3 공유 오차와 joint law

국소 실제 결함을
\[
\delta_{i,t}=E_{i,t}W_{i:0,t}\Phi_0(t,0)x_0,
\qquad G_{i,t}=C_T\Phi_L(T,t+1)W_{L:i+1,t+1}
\]
로 두면 가운데 항은 \(\Delta y_{\rm square}=G\delta\)다. 실제 \(\delta\in\mathcal E\)라는 joint enclosure를 알면 \(\Delta y_{\rm square}\in G\mathcal E\)다. \(G\mathcal E\)는 지정한 enclosure의 정확한 선형 image이며, 실제 reachable output set과 같으려면 \(\mathcal E\) 자체가 실제 공동 실현 가능한 defect set이어야 한다. 방향 \(\ell\)에서는
\[
\sup_{\delta\in\mathcal E}\ell^\mathsf T G\delta
=h_{\mathcal E}(G^\mathsf T\ell).
\tag{7.9}
\]
Absolute bound에는 \(\pm G^\mathsf T\ell\)의 두 support 값을 비교한다. 하나로 줄일 수 있는 충분조건은 **\(\mathcal E=-\mathcal E\)**이다. 0이 아닌 중심에 대한 대칭만으로는 충분하지 않다.

공유 오차가 \(\delta=P_{\rm err}\theta\)라면 map은 \(GP_{\rm err}\)다. 실제 확률모형에서 \(\operatorname{Cov}\theta=\Sigma\)가 존재하면
\[
\boxed{\operatorname{Cov}(\Delta y)=GP_{\rm err}\Sigma P_{\rm err}^\mathsf T G^\mathsf T.}
\tag{7.10}
\]
독립성 가정은 없다. 같은 \(\theta=\pm1\)를 두 번 사용하면 \((\theta,\theta)\)의 차이는 0, 합의 variance는 4다. 독립 부호 둘로 바꾸면 둘 다 variance 2가 되어 한쪽에서는 과대, 다른 쪽에서는 과소 평가한다. Cartesian box로 확대하는 결정론적 enclosure는 보수적 상계일 수 있지만, 독립 확률모형으로 바꾸는 일은 별도의 가정이다.

### 7.4 Guard와 장시간 안정성

(7.4)는 공통 실행 word에 대한 정리다. 실행 자체를 비교하려면 enabledness·label을 보존하거나 guard margin으로 같은 분기를 따라간다는 것을 귀납적으로 증명해야 한다. Guard가 \(g=\ell^\mathsf Ty-b\)이면 해당 prefix의 한쪽 support bound보다 margin이 큰 것이 충분하다. 최종 출력만 보호해서 중간 accept/reject, FIFO 또는 cache 선택까지 보존했다고 하지 않는다.

고정 alphabet에 대해
\[
p_\gamma(x)=\sup_w\gamma^{-|w|}\|CA_wx\|,
\qquad0<\gamma<1
\tag{7.11}
\]
가 모든 \(x\)에서 유한하면 이는 모든 미래 관측의 kernel \(N\)을 갖는 seminorm이고, \(V/N\)에서는 norm이다. 빈 word와 \(A_wA_a=A_{aw}\)를 이용하면
\[
\|Cx\|\le p_\gamma(x),\qquad p_\gamma(A_ax)\le\gamma p_\gamma(x).
\]
따라서 \(e_{t+1}=A_{a_t}e_t+\eta_t\)에 대해
\[
\|Ce_T\|\le\gamma^Tp_\gamma(e_0)
+\sum_{t=0}^{T-1}\gamma^{T-1-t}p_\gamma(\eta_t).
\tag{7.12}
\]
이 finiteness는 관측 quotient의 uniform exponential stability를 요구하는 실제 가정이다. 작은 \(\|E_{i,t}\|\)만으로 상태 크기나 forcing \(E_{i,t}x_t\)를 제한하지 못한다.

일반적인 시간 의존 target에 (7.12)를 적용하려면 모든 target space를 공통 공간으로 식별해 그 전이들을 제어하거나, 시간별 norm에 대해 \(p_{t+1}(A_{L,t}v)\le\gamma_t p_t(v)\)를 별도로 제공해야 한다. 유한 rectangle의 합성식 자체가 이 contraction을 주지는 않는다.

관측의 선택도 중요하다. \(A=\operatorname{diag}(1/2,2)\), \(C=(1,0)\)에서는 hidden mode가 불안정해도 \(p_{1/2}(x)=|x_1|\)다. 비교 map을 \(W_\delta=(1,\delta)\), target dynamics를 \(B=1/2\)로 두면
\[
W_\delta A-BW_\delta=(0,3\delta/2),
\quad W_\delta A^n-B^nW_\delta=(0,\delta(2^n-2^{-n})).
\tag{7.13}
\]
Mapped readout \(W_\delta\)를 보호하는 비교에서는 작은 국소 결함이 큰 장시간 차이로 이어진다. **물리적 source readout을 원래 \(C\)로 고정하면** (7.7)의 readout defect가 성장항을 상쇄하여
\[
CA^n-B^nW_\delta=(0,-\delta2^{-n})
\tag{7.14}
\]
가 된다. 따라서 (7.13)을 원래 \(C\)의 불안정성 반례로 해석하면 잘못이다. 독립 증명 검토에서 이 해석 범위를 분명히 했고 (7.14)를 추가 검산했다.

Approximate simulation/bisimulation의 composition에는 이미 [11]의 선행 이론이 있다. 그 문헌의 지정된 nonblocking synchronous composition과 여기의 typed finite rectangle은 구별된다. 본문은 필요한 map과 출력 계약을 실제로 주었을 때의 직접 합성식이다.

## 8. 연구별로 연결을 실체화하는 방법

### 8.1 HTT: 다섯 view를 하나의 관측 법칙에 놓는다

HTT의 의미는 D6가 직접 읽은 `HTT_INTEGRATED_V15.pdf`(2026-10-26)와 `DP_MZ_Parameter_Response_Research`(2026-11-23)의 정의를 유지한다.[U7] 이번 노드에서 새 repository HEAD나 더 최신 HTT 문서를 확인한 것은 아니다.

| View | 유지하는 실제 의미 | 이번 결과의 적용 조건과 귀결 |
|---|---|---|
| \(x\) | sample-by-functional tensor/field carrier | frame·단위를 고정하고 관심 tensor component를 관측공간에 넣는다. 무계 성분은 moment/domain 조건 필요 |
| \(Q\) | 선언한 body의 gauge/margin | 그 gauge 자체 또는 필요한 pullback을 보존한다. Carrier 성분의 선형 closure만으로 비선형 \(Q\) 보존은 나오지 않음 |
| \(\Pi_\phi(c\mid\eta,L)\) | matched law의 strict exceedance surface | 실제 event indicator를 관측으로 지정; threshold/body 변화에는 boundary 항 추가 |
| \(F\) | \(F_{\rm cert}=x_C/U\), directional \(F_{\rm sup}\), 별도 measure의 \(F_\nu\) | 세 의미를 구별한다. Ratio에는 분모 하한, support와 occupancy에는 해당 body·measure 보존 필요 |
| \(G_F\) | cross-depth dependence를 보존하는 structured path/transport | depth별 marginal을 넘어 joint path law와 공유 correlation을 유지 |

다섯 view는 richer carrier와 공동 법칙에서 나오는 관측이다. 각각 독립 likelihood로 곱하지 않는다. \(G_F\)를 BKM metric의 다른 이름으로 바꾸지 않는다. 고정된 관측함수의 기대값이 보존된다는 사실과, 법칙·threshold·body에 의존하는 view 전체가 보존된다는 사실도 구별한다.

**움직이는 event와 구현 오차를 함께 넣는 귀결.** 공통된 classical carrier에서 실제 법칙 \(P\), 복원 법칙 \(Q\), event functions \(f,\widehat f\)를 두고 \(\|f-\widehat f\|_\infty\le\eta\)라 하자. \(A=1_{\{f>0\}}\)에 대한 T3의 상계를 \(\mathfrak b_A\)라 쓰면
\[
\boxed{|P(f>0)-Q(\widehat f>0)|
\le\mathfrak b_A+Q(|\widehat f|\le\eta).}
\tag{8.1}
\]
증명은 같은 event의 법칙 차이와 \(Q\) 아래 event 이동을 더하는 것이다. 두 event의 symmetric difference는 \(\{|\widehat f|\le\eta\}\) 안에 들어간다. Strict exceedance와 threshold atom도 이 band에 포함된다. 이 식에서 \(\eta\)는 T4/D8/D9로 얻은 실제 출력 오차 상계가 될 수 있다. (8.1)은 고전 공동 carrier의 event 식이며, 비가환 spectral projections를 동일한 점별 부등식으로 취급하지 않는다.

법칙 차이를 한 번의 KL bound \(D(P\Vert Q)\le\xi\)로 제어하는 경우 \(\mathfrak b_A\le\sqrt{\xi/2}\)를 사용할 수 있다. 반면 관심 event의 backward closure를 실제로 갖추면 \(\mathfrak b_A=0\)일 수도 있다. 그러면 남는 것은 구현·threshold가 event를 옮기는 오차다.

\(F_{\rm cert}\)의 경우 \(U,\widehat U\ge u_*>0\)이면
\[
\left|\frac{x_C}{U}-\frac{\widehat x_C}{\widehat U}\right|
\le\frac{|x_C-\widehat x_C|}{u_*}
+\frac{|\widehat x_C|\,|U-\widehat U|}{u_*^2}.
\tag{8.2}
\]
분모가 0으로 접근하면 numerator 오차만으로 ratio를 제어할 수 없다. 이처럼 비선형 view마다 필요한 consumer 조건을 명시한다.

\(G_F\)가 경로에 의존하면 관측 carrier를 필요한 joint history까지 올려야 한다. 경로함수를 상태함수로 바꾸기 위해 기억을 추가할 수 있고, 이후 동일 미래 관측의 quotient로 줄일 수 있다. 그 quotient가 유한하다는 것은 별도 realization theorem이다. D2의 sofic/SFT 구별, D7-P의 weighted rank와 positive realization 구별을 유지한다.

### 8.2 통계물리와 deformation response

상대엔트로피 \(D\)는 무차원 nats이고 물리적 엔트로피는 \(S_{\rm phys}=k_Bh\)다. 고정 Hamiltonian \(H\), 온도 \(T>0\), Gibbs prior \(\sigma=e^{-H/(k_BT)}/Z\)에 대한 D6의 Pythagorean identity로
\[
F_T(\rho)-F_T(P\rho)=k_BT\,D(\rho\Vert P\rho),
\quad F_T(\rho)=\operatorname{Tr}\rho H-k_BT\,h(\rho).
\tag{8.3}
\]
따라서 T3의 \(D_i\)는 선언한 Gibbs prior 아래의 복원 자유에너지 비용으로 읽을 수 있다. \(H\)가 보존 관측공간에 있을 때에만 같은 에너지에서의 순수 entropy 차이로 줄어든다. 단계별 \(H,T\), prior 또는 관측 제약이 바뀌면 열·일과 직접 deformation 항을 다시 포함해야 한다.

D6의 정칙한 faithful family \(\rho_s=e^{\mathscr K_s}/\operatorname{Tr}e^{\mathscr K_s}\)에 대한 response
\[
\partial_s\langle A_s\rangle
=\langle\partial_sA_s\rangle+g_{\rho_s}(A_s,\partial_s\mathscr K_s)
\tag{8.4}
\]
는 BKM regularity와 모델 가정 아래의 미분식이다. 여기서 \(g_\rho(A,B)=\int_0^1\operatorname{Tr}[\rho^t(A-\langle A\rangle I)\rho^{1-t}(B-\langle B\rangle I)]\,dt\)이고 \(\mathscr K_s\)는 무차원 exponent다. T3는 그런 매끈한 미분을 요구하지 않는 finite comparison이다. 따라서 매끈한 영역에서는 (8.4)로 국소 민감도를 얻고, 경계·rank 변화·불연속 inference에서는 실제 상태 차이와 (6.8)/(8.1)을 사용한다. 이를 같은 의미의 deformation이라고 자동 통합하지 않는다.[U7,U8]

### 8.3 비가환 기하와 양자기초론

관측 \(\mathcal S\)의 쌍대 state geometry는 T3에 직접 들어간다. 지정한 Lipschitz seminorm \(L\)로
\[
d_L(\rho,\eta)=\sup_{A=A^*,\ L(A)\le1}|\operatorname{Tr}(\rho-\eta)A|
\]
를 정의하면, Heisenberg connection이 어떤 \(\kappa>0\)에 대해
\(L_{\rm in}(\Phi^*A)\le\kappa L_{\rm out}(A)\)를 만족할 때
\[
d_{L_{\rm out}}(\Phi\rho,\Phi\eta)
\le\kappa\,d_{L_{\rm in}}(\rho,\eta)
\tag{8.5}
\]
가 정의에서 바로 따른다. \(\Phi^*A/\kappa\)를 입력 unit ball에 넣으면 된다. \(L\)의 kernel이 scalar로 제한되는 등의 실제 metric 조건은 별도로 유지한다.

Spectral triple을 쓰려면 해당 Dirac operator와 domain, Lip-norm이 주어져야 한다. 선형 관측 quotient만으로 spectral geometry가 정해지지 않는다. 양자기초론에서도 compatible expectation values, positive state realization, noncontextual hidden-variable realization, CPTP section은 각각 다른 문제다. D5의 context gluing과 orientation 정보, D6의 positive/non-CP section은 이 구별을 제공한다.[U6,U7]

### 8.4 VigilODE와 algebraic numerical analysis

D8의 source-grounded residual construction에서는 stage defect vector \(d\)가
\[
d=(I-\mathcal K_{\rm st})^{-1}D_{\rm st}^{-1}U\eta,
\quad
\Delta y=G_{\rm V}\eta,
\]
\[
G_{\rm V}=(C_{\rm out}\otimes I)
(I-\mathcal K_{\rm st})^{-1}D_{\rm st}^{-1}U
\tag{8.6}
\]
형태로 전달된다. \(\mathcal K_{\rm st}\)는 strictly lower stage operator여서 역원은 유한 합이다.[U10] 이 \(G_{\rm V}\)를 T4의 실제 injection-to-observation block으로 쓸 수 있다.

이때 \(C_{\rm out}\)에는 main solution뿐 아니라 embedded estimate, dense output, event/guard 등 실제 보호할 출력을 포함해야 한다. Residual port의 단위도 유지한다. 예컨대 RHS 오차가 stage increment 식으로 들어가면 \(h\delta f\)와 같이 필요한 step factor를 포함한다. 실제 nonlinear stage의 mean Jacobian이나 resolvent norm은 별도의 증명·상계 없이는 알려진 상수로 취급하지 않는다.

D7-P의 rooted-tree algebra와 D8의 W-tree closure는 word closure보다 더 많은 연산을 보존한다. Hadamard product와 계수 연산에 대한 ideal/invariance 조건이 필요한 모형에 선형 word quotient T2를 그대로 대입하지 않는다. 같은 linear stability function을 갖는다는 사실만으로 nonlinear order나 dense-output correctness가 보존되는 것도 아니다.

현재 적용의 authority는 D8에서 읽은 dated source snapshot이다. D8는 remote main `8d0c79184e09efb5bdadc24a6315c60a71a44264`와 research ref `933922495045796c99c530b0f1f1efd8fec83ed0`의 범위를 구별했다. 이번 D10은 새 HEAD를 조회하거나 Rust build·integrator를 실행한 기록이 아니다.

### 8.5 Kernweave, control, automata/coding

D9의 exact serial semantics를 기준으로 각 configuration 또는 표현 사이의 \(W_{i,t}\)를 지정하면 T4가 실제로 다른 표현 수준을 연결한다.[U11] Rounding·saturation·frame reset·stable tie order·FIFO witness를 의미론에 포함해야 한다. Exact affine scan의 associativity를 단계별 rounding map으로 그대로 옮길 수 없다는 D9 반례는 그대로 유지된다.

공유 cache/residual/rounding source는 같은 error tag로 남긴다. \(\delta=P_{\rm err}\theta\)와 (7.10)이 이 의존성을 유지한다. Precision frontier도 future cost가 의존하는 format/layout/cache state를 포함해야 한다. T4는 이를 제거해 주는 정리가 아니라, 선택한 candidate의 관측·guard 오차를 합성하는 정리다.

Coding 쪽에서는 declared linear fault space \(\mathcal E\)에 대해 detector \(H\), output error map \(G\)가
\[
\ker(H|_{\mathcal E})\subseteq\ker(G|_{\mathcal E})
\tag{8.7}
\]
를 만족하면 모든 undetected fault가 관측에 보이지 않는다.[U11] Error refinement \(P_{\rm err}:\mathcal E'\to\mathcal E\)에 대해 \(H'=HP_{\rm err}\), \(G'=GP_{\rm err}\)로 두면 같은 성질이 보존된다. 실제로 \(H'e'=0\)이면 \(P_{\rm err}e'\in\ker H\), 따라서 \(G'e'=0\)이다. 이것은 typed fault refinement에 대한 자연성이고 detector의 실행 비용이나 신뢰성을 자동 보장하지 않는다.

D9에서 원 spec, seed implementation, management 문서, 제한된 PythonFabric 동작을 읽은 범위만 재사용한다. 실제 RTL 전체, FPGA timing, resource utilization 또는 양산 hardware 성능을 이 문서에서 검증했다고 하지 않는다.

## 9. 통합된 구조와 교환 조건

네 정리를 연결하면 다음 원리가 나온다. 먼저 선언한 미래 문맥에 대해 관측을 닫고, 필요한 구조를 보존하는 quotient 또는 section을 구성한다. 이후 실제 admissibility 조건으로 completion을 실현하고, 표현 간 connection의 결함을 보호할 관측까지 전달한다. 이 원리는 실제 map과 증명으로 구현되며 모든 범주를 하나로 동일시하지 않는다.

| 교환 또는 합성 문제 | 충분하거나 정확한 조건 | 실패를 드러내는 대상 |
|---|---|---|
| 현재 관측 → 미래 동역학 | context closure, enabledness | 다른 continuation language |
| 공동 witness → inverse limit | compact finite-profile realization 또는 별도 완비성 정리 | finite witness는 있으나 admissible global witness가 없음 |
| 관측 quotient ↔ jet reduction | \(\operatorname{Tor}_1(D,R_n)=0\) | 추가 kernel과 관측 정보 손실 |
| finite jets → formal quotient | finite completeness와 실제 pro-zero/ML | 비완비 carrier의 새 formal states, 일반 tower의 `lim¹` |
| set quotient → higher witness | groupoid/path coherence를 보존하는 비교 | automorphism·composition 정보 손실 |
| observable dynamics → exact expected outputs | backward closure (6.11) | 관측공간 밖으로 나간 pullback |
| exact observable dynamics → entropy contraction | 예: \(P\Phi=\Phi P\)를 추가 | hidden coherence 생성 |
| positive section → quantum channel | complete positivity를 별도 확인 | negative Choi eigenvalue |
| local connection defect → protected output | T4에 readout·initialization·guard 포함 | 서로 다른 출력/실행을 비교하는 오류 |
| local smallness → uniform time control | finite \(p_\gamma\), bounded actual forcing 등 | 드러난 불안정 모드 |
| independent bounds → joint statistical model | 실제 joint law와 shared port map | 사라진 correlation과 잘못된 variance |

유한체에서는 (5.3)이 관측 fiber의 정보량을 주고, 양의 상태에서는 (6.8)이 복원 비용을 관측 오차로 바꾸며, 실제 실행에서는 (7.4)/(7.7)가 결함을 전달한다. 이 세 수량의 역할이 연결되었다. 동일한 entropy나 동일한 norm이라고 한 것은 아니다.

## 10. 문헌 비교와 priority 판단

이번 문헌 작업은 핵심 원전의 정리와 조건을 확인하는 bounded comparison이다. 광범위한 신규성·우선권 조사는 완료하지 않았다. 다음은 검증된 선행 토대와 이번 노드가 실제로 추가한 조합을 구별한 것이다.

| 토대 | 확인한 문헌 또는 선행 노드 | D10의 직접 유도 | 남는 범위 |
|---|---|---|---|
| Behavioral quotient/final semantics | Rutten; Kurz–Pattinson [1,2] | filtered common-witness profile의 compact realization와 connection 조건 | 일반 내부 topos/choice에 대한 자동 이전 없음 |
| Tor, completion, derived limit | Stacks [4–6], D3/D4 | uniform context horizon을 갖는 dynamics quotient의 jet exact sequence와 sharp overhead | 일반 비선형/무한 모듈 확장 미해결 |
| Homotopy limits | Avigad–Kapulkin–Lumsdaine; Hirschhorn [7,8] | additive observable witness의 completion 및 natural connection | arbitrary higher descent·HoTT mechanization은 수행하지 않음 |
| Entropy projection와 상태거리 | D5–D7; Watrous [9,10]; Weis [12] | nonlinear section의 signed-defect 합성과 consumer-sensitive bound | 실제 데이터에서 local entropy를 인증하는 조건 별도 |
| Approximate simulation/composition | Girard–Pappas [11] | 시간·수준 가변 connection의 이중합, source readout 보정, shared ports | arbitrary feedback/network synthesis, hardware optimality는 결론 아님 |

T2의 Tor/Smith mechanism은 D3/D4에서 이미 사용한 표준 원리다. 이번에는 그 앞에 finite word-context closure를 넣고, 그 뒤에 observable quotient의 최소성·connection 합성·formal precision·finite information count를 붙였다. T3/T4도 trace duality·Pinsker·telescoping이라는 확립된 원리로부터 직접 구성했다. 이 합성의 유용성과 문헌적 신규성은 서로 다른 판단이다.

검색 결과에서 논문의 연도·종류가 불분명한 항목은 권위 자료로 사용하지 않았다. Rutten의 CWI PDF는 크기 제한으로 직접 열리지 않아 동일 논문의 학술기관 mirror와 본문 정리 9.3을 확인했다. Kurz–Pattinson PDF의 텍스트 추출은 깨져 있었으므로 이번 인용은 저자기관의 abstract/metadata 범위이며 상세 theorem을 전용하지 않았다. 이 접근 한계를 직접 유도한 T1의 증명으로 보완했다.

## 11. 실제 검산과 증명 검토

### 11.1 재현 가능한 주 검산

`FRG_DAD_D10_exact_checks.py`를 실제 실행했고 exit code 0을 얻었다. 실행 환경은 Python 3.12 계열, SymPy 1.14.0이며 정확한 Python patch version은 결과 JSON에 기록했다. 주 검산의 **357개 record는 모두 exact arithmetic**이다.

| 검산 묶음 | 범위 | 결과 record |
|---|---|---:|
| DVR/jet | \(\mathbb F_2[\epsilon]/\epsilon^n\), \(m=1,\ldots,5\), \(n=1,\ldots,6\); 27,300개 입력 상태의 kernel/image/fiber, 전이 surjectivity, ghost와 Tor 전이 | 280 |
| 시간×수준 | 3수준×3시간의 비가환 유리수 fixture, 두 이중합, shared covariance, hidden-mode 식 | 21 |
| 교차 검산 | Kraus TP/unital, backward observables, \(n=1,\ldots,5\) 상태와 entropy identity, non-CP Choi, witness/guard, precision overhead, readout·initialization 보정과 상쇄 | 56 |
| 합계 | 통합 script의 실제 실행 결과 | **357** |

Wolfram Language도 별도로 Smith row reduction, 단어 행렬식, 비가환 commutator, 공유 covariance 및 qubit Kraus/Choi/repeated-state 항등식을 exact 값으로 확인했다. 응답 원문은 재현 묶음에 보존했다. 이 유한 계산으로 inverse limit, homotopy theorem, 모든 quantum state에 대한 부등식의 증명을 대체하지 않는다.

재현 명령은 다음과 같다.

```bash
python3 FRG_DAD_D10_exact_checks.py
```

기본 출력은 script와 같은 위치의 `FRG_DAD_D10_exact_checks.json`이다. Argument로 다른 출력 JSON 경로를 지정할 수 있다. Script는 독립 파일로 동작하며 predecessor 보고서나 network access를 필요로 하지 않는다.

### 11.2 한 차례의 독립된 수학 검토와 실제 교정

후보 정의·정리·증명을 담은 packet을 별도의 검토에 전달했고, 핵심 단계의 직접 재유도를 받았다. 핵심 Tor/Smith/pro-zero/정밀도 및 quantum telescope, 시간×수준 identity에서 남은 대수적 gap은 발견되지 않았다. 다음 적용 조건은 그 검토를 반영해 명시적으로 수정했다.

1. Compact connection의 연속성을 말하려면 각 finite-level map도 연속이어야 한다. Profile별 실현은 전역 연속 lift를 주지 않는다.
2. Absolute support bound를 한 값으로 줄이려면 중심이 0인 대칭 \(\mathcal E=-\mathcal E\)가 필요하다.
3. Hidden-mode 성장은 mapped readout에 대한 명제다. 원래 물리 출력에서는 (7.14)의 readout correction이 성장항을 상쇄한다.
4. Choi 입력 \(\Omega\)와 음의 방향을 검출하는 antisymmetric test vector를 구별했다.
5. 고정 공간의 observable contraction norm을 시간 의존 공간에 적용할 때 필요한 식별 또는 시간별 contraction 가정을 명시했다.
6. \(G\mathcal E\)가 enclosure의 image라는 사실과 실제 reachable set과 같다는 주장을 구별했다.

이는 독립된 사람의 심사나 proof assistant의 formal verification을 뜻하지 않는다. 해당 검토의 원 실행에는 7점 floating Pinsker smoke check도 포함되어 있었으며, 그 기록은 보존하되 **정리 근거·exact 집계·주 검산 357개에서 제외했다**. 이번 결과는 수치적 solver 성능이나 수치해석 실험에 의존하지 않는다. 보조 검토의 원 실행 코드·stdout·복원 한계는 별도 파일에 명시했다. 추가 검토 루프는 실행하지 않았다.

### 11.3 증거 상태

| 주장 | 상태와 실제 근거 |
|---|---|
| T1 compact profile realization | derived: nested compact witness proof; coalgebra/finite-limit antecedents literature-supported |
| T2 context–jet quotient, Tor, pro-zero, overhead | derived: Noetherian closure, exact sequence, Smith 좌표 증명; finite cases exact checked |
| T2 additive homotopy completion | derived with literature-supported Milnor/ML inputs; HoTT mechanization은 하지 않음 |
| T3 entropy/observable composition | derived with established Pinsker; qubit case exact checked |
| T4 two-axis identity 및 output corrections | derived: typed telescoping; rational fixture exact checked |
| HTT/VigilODE/Kernweave 적용 지도 | source-grounded, conditional on actual maps/observables/ports; 새 production implementation은 없음 |
| 전 범주의 보편 통합, 문헌적 priority | 주장하지 않음; 선택한 정리의 범위를 넘는 연구 목표 |

## 12. D10 종료 상태와 다음에 남은 수학

이번 노드의 목표였던 **공통 관측–실현–연결 구조를 실제 합성 정리와 반례로 정식화하는 작업은 완료**했다. D1–D9의 모든 주장을 새로 검증했다거나, 각 응용 프로젝트의 전체 이론·구현을 완료했다는 뜻은 아니다.

현재 세 주된 route의 disposition은 다음과 같다.

| Route | 이번에 해결한 범위 | 남아 있는 정확한 문제 |
|---|---|---|
| 대수·형식 변형·homotopy | finite complete DVR의 context closure, jet quotient, witness completion과 자연성 | 일반 nonlinear observation algebra에서 유한 closure/정밀도 교환을 보장하는 조건 |
| 상태·entropy·통계 | finite-dimensional channel의 moment descent, 복원 비용의 출력 전달, contraction 가정의 반례와 수선 | 실제 HTT/statphys 모형에서 관측 가능한 자료로 local \(D_i\)를 인증; unbounded/normal extension의 가정 충족 |
| 실행·control·coding | typed 시간×수준 결함, joint error 및 관측·초기조건 교정 | 선택한 실제 stage/kernel block의 \(W_{i,t}\), joint ports, guard margins와 cost를 구체화 |

일반 비선형 확장에서 ambient algebra가 Noetherian이라는 사실만으로 관측 subalgebra chain이 안정화하지는 않는다는 D1의 반례를 출발점으로 삼을 수 있다. 따라서 자연스러운 후속 순수수학 질문은 다음처럼 좁혀진다.

> **완비 계수환 위의 지정한 다항식 동역학과 관측대수에서, 미래 문맥 closure가 유한하게 생성되고 formal reduction과 compatible한 조건은 무엇인가? 그 조건이 실패할 때, finite presentation 또는 derived witness로 어느 정보를 보존할 수 있는가?**

이것은 T2의 finite-linear 가정을 제거하려는 명시적 다음 질문이다. 이 문서에서는 그 일반 정리가 증명되었다고 하지 않으며 새 연구 cycle을 자동 실행하지 않는다. 응용을 먼저 선택하는 경우에는 전체 저장소보다 하나의 actual observable/transition block을 정해 T3/T4의 사전을 실체화하는 것이 다음 bounded task다.

## 13. 참고문헌

아래 URL은 실제 확인한 원전 또는 원저자·원기관의 자료다. 구체적인 이번 증명은 본문에 있고, 참고문헌의 정리를 가정 범위 밖으로 전용하지 않았다.

1. J. J. M. M. Rutten, *Universal coalgebra: a theory of systems*, Theoretical Computer Science 249 (2000), 3–80. DOI 10.1016/S0304-3975(00)00056-6. [CWI record](https://ir.cwi.nl/pub/48), [열람한 기관 mirror](https://fldit-www.cs.tu-dortmund.de/~peter/Rutten/UniversalCoalgebra.pdf). §9, Theorem 9.3 및 deterministic-system 예시 확인.
2. A. Kurz and D. Pattinson, *Coalgebraic modal logic of finite rank*, CWI SEN-R0222 (2002). [기관 원문과 metadata](https://ir.cwi.nl/pub/4190). 이번 사용은 abstract의 finite-observation/finite-step equivalence 범위; PDF body text 추출 제한.
3. The Stacks Project, [Tag 086J, Lemma 4.21.7](https://stacks.math.columbia.edu/tag/086J): cofiltered finite nonempty sets의 inverse limit.
4. The Stacks Project, [Tag 00LY, §10.75, Lemma 10.75.2](https://stacks.math.columbia.edu/tag/00LY): Tor exact sequence; functoriality와 flatness.
5. The Stacks Project, [Tag 0BNH, §10.97, Lemmas 10.97.1–2](https://stacks.math.columbia.edu/tag/0BNH): finite Noetherian module completion과 exactness.
6. The Stacks Project, [Tag 07KV, §15.88](https://stacks.math.columbia.edu/tag/07KV): inverse systems of abelian groups, derived inverse limits, ML 조건.
7. J. Avigad, C. Kapulkin, P. L. Lumsdaine, *Homotopy limits in type theory*, [arXiv:1304.0680v3](https://arxiv.org/abs/1304.0680v3). D4에서 본문을 사용했고 D10에서 원전 identity/범위 재확인. Graph diagrams와 type-theoretic construction의 범위를 유지.
8. P. S. Hirschhorn, *The homotopy groups of the inverse limit of a tower of fibrations*, [arXiv:1507.01627v1](https://arxiv.org/html/1507.01627v1), Theorem 2.1. Group/pointed-set 범위와 fibration 조건 확인.
9. J. Watrous, *The Theory of Quantum Information* (2018), [원저자 chapter 5](https://jhwatrous.github.io/TQI.5.pdf), Theorem 5.35(DPI), Theorem 5.38(quantum Pinsker). 책의 base-2 logarithm을 본문 nats로 변환했다.
10. J. Watrous, 같은 책, [원저자 chapter 3](https://jhwatrous.github.io/TQI.3.pdf), Corollary 3.40, eq. 3.241: positive trace-preserving map의 trace-norm contraction.
11. A. Girard and G. J. Pappas, *Approximation Metrics for Discrete and Continuous Systems*, IEEE TAC 52(5) (2007), 782–798. DOI 10.1109/TAC.2007.895849. [원저자 PDF](https://georgejpappas.org/papers/J29.pdf), §V: specified nonblocking synchronous composition, language/simulation/bisimulation metrics와 reachability metric의 구별.
12. S. Weis, *Continuity of the Maximum-Entropy Inference*, Communications in Mathematical Physics 330 (2014), 1263–1292. [arXiv:1202.3116v2](https://arxiv.org/abs/1202.3116v2). D6 projection/continuity의 문헌적 배경; 이번 합성식은 본문에서 직접 증명했다.

## 14. 선행 사용자 연구 자료

이 문서의 U 표지는 날짜가 있는 연구 checkpoint를 가리킨다. 각 source의 local bytes와 SHA-256, 파일 identity는 동봉 `D10_verification_manifest.json`에 있다. 현재 원저장소의 최신 상태를 뜻하지 않는다.

- **[U0]** [FRG_theory_R1-R10_checkpoint.md](https://chatgpt.com/library?file_id=libfile_38f51ccfbcf881919d71bd910b356058&account_id=personal)
- **[U1]** [FRG_DAD_theory_cycle_20261129.md](https://chatgpt.com/library?file_id=libfile_7613b5556f24819199a84a507b9de7b6&account_id=personal)
- **[U2]** [FRG_DAD_D1_algebraic_descent_20261129.md](https://chatgpt.com/library?file_id=libfile_58f5c0efccdc8191998d23a71be1c7d7&account_id=personal)
- **[U3]** [FRG_DAD_D2_witness_dynamics_20261129.md](https://chatgpt.com/library?file_id=libfile_6fe404d8ae148191abac226dfd68d583&account_id=personal)
- **[U4]** [FRG_DAD_D3_formal_deformation_20261129.md](https://chatgpt.com/library?file_id=libfile_78124ea90c248191b9884451406be643&account_id=personal)
- **[U5]** [FRG_DAD_D4_homotopy_topos_20261129.md](https://chatgpt.com/library?file_id=libfile_a79230c909a08191a3e82673d64390a8&account_id=personal)
- **[U6]** [FRG_DAD_D5_noncommutative_geometry_20261129.md](https://chatgpt.com/library?file_id=libfile_4d47e58d19c08191851a155ee54d6a13&account_id=personal)
- **[U7]** [FRG_DAD_D6_entropy_operator_deformation_20261130.md](https://chatgpt.com/library?file_id=libfile_35837f1023b08191a15877436fb2ea2d&account_id=personal)
- **[U8]** [FRG_DAD_D7_infinite_realization_20261130.md](https://chatgpt.com/library?file_id=libfile_fe6bb16e6070819188ba185f222a22d0&account_id=personal)
- **[U9]** [FRG_DAD_D7P_algebraic_realization_20261130.md](https://chatgpt.com/library?file_id=libfile_e3a959c1e0c88191bd972b5a413ea43b&account_id=personal)
- **[U10]** [FRG_DAD_D8_vigilode_structural_analysis_20261130.md](https://chatgpt.com/library?file_id=libfile_64d12edd11f081918d6c0b7fb288c179&account_id=personal)
- **[U11]** [FRG_DAD_D9_kernweave_execution_theory_20261130.md](https://chatgpt.com/library?file_id=libfile_81f95d23152481918226254823950012&account_id=personal)

재현 묶음에는 이 보고서, standalone exact-check script/JSON, 보조 증명, 독립 검토, 원전 확인 목록, 입력 hash manifest와 최소 continuation note를 포함한다. 외부 원 논문의 전문은 재배포하지 않는다.
