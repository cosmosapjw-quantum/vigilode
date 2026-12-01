# OD-7: 희소 경로 LU의 기본 선택 규칙

소유자 승인: 2026-12-01, 원문 "제안 승인" (UC-P1 제안: 추정치가 저장 원소당 10 flop을 넘으면 supernodal).

한 일:
- `SparseLuPath::FlopThreshold`와 상수 `SPARSE_LU_FLOPS_PER_ENTRY = 10`. faer의 추정치와 비교 규칙을 그대로
  쓰고 문턱 매개변수만 10/40으로 준다(`LU_SUPERNODAL_RATIO_FACTOR = 40`은 faer 0.24.4의 비공개 상수라
  이 파일에 복사해 두었다. faer를 올리면 다시 확인해야 한다. 아래 test가 어긋남을 잡는다).
- `SparseLuPath::default()`가 이 변형이다. 기록 `SparseLuPathRecord::FlopThreshold`(`flop-threshold`).

바뀌지 않은 것:
- 경로를 받지 않는 생성자(`SparseDirectSolver::try_new_symbolic`, `SparseLuStageClient::new`)는 계속
  `LibraryDefault`이고 비트가 같다. 과거 기록의 재현 명령도 그대로 유효하다.
- facade(`VigilODE::solve_sparse`, `StagePolicy::SparseDirect`)는 여전히 호출자가 경로를 말한다.
  `SparseLuPath::default()`를 쓰는 호출자만 새 기본값을 얻는다.
- 카탈로그, 카탈로그 버전, 기본 경로, 자격.

고친 기존 test: 네 경로를 순회하도록 목록 세 개를 늘렸고, "경로를 안 준 생성자의 경로"를
`unwrap_or_default()`로 비교하던 줄을 `LibraryDefault`와 비교하게 바꿨다.
새 test: `the_threshold_path_is_the_default_value_and_decides_at_its_own_constant`
(2D 144·576, 3D 27·216 unknowns에서 어느 경로인지 비트로 확인).

변이 4개 모두 검출: 상수 40, 상수 2, 기본값을 `LibraryDefault`로, 경로 없는 생성자를 `FlopThreshold`로.

한계: 상수 10은 UC-P1 표를 보고 고른 값이고 다른 자료로 검증하지 않았다. 인수분해 1회당 solve 8회
기준이다. 시간 측정은 이번에 하지 않았다. 독립 검토 없음.
