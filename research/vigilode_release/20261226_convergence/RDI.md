# 통합 단계·제약·저장 배치·출처 대조

각 칸은 해당 번호의 수학적 검토와 실제 구현/실험을 함께 기록한다. F01·F05, 외부 분류, P21 및 Mass의 표는 각각 별도 문서에 있다.

| 단계 | F02·F03·F04 및 H1 | F06 | 감사 F2·F3 빌드와 정본 |
|---|---|---|---|
|R1 / C1|통합 단계의 차수와 DAE 제약은 다르다. 고정 문제군의 F02 실패를 재생했다.|같은 J를 서로 다른 저장 순서로 표현할 수 있다. 기존 packed 대조군 두 개가 같은 규약을 쓴다는 것을 확인했다.|빌드와 해당 입력의 대응이 필요하다. 3개 부모를 통합하고 독립 출력 경로를 만들었다.|
|R2 / C2|x′=−2x+z, 0=z−x−exp(−t), x(0)=1,z(0)=2에서 z=x+exp(−t)다. df/dt와 질량 diag(1,0)를 입력했다.|공개 구현은 fd.rs의 dense_from_band, 너비 w=l+u+1, offset iw+j+l−i다. 과거 구현은 (u+i−j)n+j다.|공유 mtime 키가 빌드 동등성을 보장하지 않는다. 과거 stale 기록은 비교에서 배제했다.|
|R3 / C3|x′+x=exp(−t)라서 x=(1+t)exp(−t), z=(2+t)exp(−t)다. dae.rs에 시간별 해를 구현했다.|행 i의 열은 max(0,i−l)부터 min(n,i+u+1) 미만이다. 시작점과 길이로 활성 slice만 복사한다.|동일 파일 바이트, 동일 트리, 동일 실행을 구분했다. 기준 코드 SHA와 실행 파일 해시를 따로 기록한다.|
|R4 / C4|투영 유무와 계수 변경을 분리한다. 20·40·80·160·320 스텝, F02 및 F03 on/off를 실행했다.|전체 n² 출력은 선할당해야 한다. 길이 덧셈·곱셈·isize 바이트 한계와 geometry를 검사한다. 메모리 고갈까지 처리하는 보장은 없다.|희소 checkout의 누락 fixture가 첫 빌드를 막았다. 해당 coefficient snapshot을 추가하고 새 타깃에서 실패를 재현했다.|
|R5 / C5|최대 상태 오차는 max abs(y−exact)/(1+abs(exact)), 제약은 abs(z−x−exp(−t)). 한 번에 적분한 종점과 매 단계 재시작한 격자 최대를 분리했다.|공개 배치용 assemble_from_facade_band를 추가하고 과거 메서드의 잘못된 설명을 고쳤다. 각 fill 전에 scratch를 초기화한다.|bare rustc는 Cargo 의존성 구조와 맞지 않았다. 임시 예제는 noclobber로 설치 후 동일 내용만 제거한다. 기존 테스트의 숫자 계측은 별도 복사본에서 수행했다.|
|R6 / C6|일괄 fixed 결과는 시작과 끝 두 상태만 저장한다. 최초 n+1 가정은 실패했다. 별도 재시작은 t 차의 반올림이 달라져 동일 궤적 주장을 하지 않는다.|비대칭 l=1,u=2,n=5, 명시적 J와 별도 band 숫자를 사용했다. J·1=−1로 y=exp(−t)1이 독립 해다.|before.log에서 5/6 실패를 확인했다. 같은 worktree에서 수정 후 재빌드했고 별도 measurement 프로필로도 검산했다.|
|R7 / C7|80스텝 F02와 F03 off는 제약 3.9983573e−6, 종점 1.9018612e−6, 320 solves다. F03 on은 0, 1.4235245e−9, 400 solves다. AS_final.json과 교차한다.|공개 banded, 직접 dense, scratch 기반 dense 세 Rodas5p 호출에서 상태·시각 배열이 같다. Atomic으로 실제 callback 소비를 확인했다.|같은 solver 출력과 byte identity를 분리했다. 3회 mass 조사에서 시간을 제외한 의미 동등성을 확인했다.|
|R8 / C8|160→320의 종점 관측차수 log2(E160/E320)는 약 2.001과 2.997이다. F03 on의 재시작 격자 제약은 ≤1.12e−16이다. 일반 DAE 차수 증명은 미결이다.|O(nw) 변환의 범위는 조립뿐이다. 새 API를 명시 호출한 테스트는 mutex와 n² 복사를 사용한다. 기본 solve의 메모리·속도 이득은 미측정이다.|외부 ENVIRONMENT와 과거 manifest의 기준이 다르다. external/replay.py가 차이를 검출하며 역사 파일을 재작성하지 않았다.|
|R9 / C9|F04는 DAE에서 제외했다. 명시 DOPRI 환원과 비가환 split은 Rust 계약으로 확인했다. MathHarness H1의 스칼라 주해 생존 변이 4건이 전체 탐침에서 걸렸다.|패딩 NaN은 무시, 활성 NaN·길이 오류·usize 초과는 거부했다. 실패 후 빈 fill은 과거 값을 노출하지 않았다.|설치된 rustc 1.100.1과 manifest의 최소 버전·stable·과거 문서상 고정 버전은 별도 개념이다. 과거 실행 환경 오염 여부는 추정하지 않았다.|
|R10 / C10|H1 interval은 baseline true, dense-interior false, 나머지 3개 null이다. 4개 검출은 복합 탐침 기준이다. 새 solver로 승격하지 않았다.|이전 F06 microbench는 packed에 한정한다. 공개 경로 전용 allocator, 재진입, 기본 경로 비용은 M13으로 보낸다.|S01에서 교차 커밋 mtime 재현을 자동화하고 Q13에서 MSRV와 전수 CI를 분리한다. 현행 기록은 두 전체 워크스페이스 회귀의 증거가 아니다.|

원본 파일은 DAE.csv, AS_final.json, H1.json, endpoint.txt, MASS_REPEAT.json과 TESTS.txt다. 이전 12월 14일 후보의 동일성이나 확인자료에서의 성공을 주장하지 않는다.
