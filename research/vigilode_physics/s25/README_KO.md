# S25 작업 폴더

현재 결과와 다음 실험은 [STATUS_KO.md](STATUS_KO.md)에 있다. 이 문서는 사용법만 다룬다.

- `steps/<ID>/`: 한 단계의 검산 `check.py`, 설명 `NOTE_KO.md`, 기록 `result.json`, 작은 표
- `lib25.py`: 여러 단계가 함께 쓰는 검산 함수. S24 코드는 `../20261231_s24`에서 불러 쓰고 복사하지 않는다.
- `ledger.py`: 기록을 검사하고 STATUS_KO.md를 만든다.
- `test_tools.py`: 위 두 도구의 시험과 음성 대조

## 단계 재생

~~~bash
python3 research/vigilode_physics/s25/steps/S0/check.py --replay
python3 research/vigilode_physics/s25/ledger.py --check
~~~

`--replay`는 값과 표를 다시 계산해 기록과 비교하고 아무것도 쓰지 않는다. 인자 없이 실행하면 기록과 원자료 로그를 새로 쓴다. 이 방식은 아직 커밋하지 않은 마지막 단계에만 쓰며, 커밋한 단계에서는 거부된다. S0는 보존 폴더의 인계문을 읽으므로 그 폴더가 있는 호스트에서만 재생된다.

비교는 마지막 비트까지 본다. result.json의 `environment`와 다른 라이브러리나 CPU에서는 값이 어긋날 수 있다. 그때는 해당 단계의 판정 기준으로 수치 동등 여부를 따로 판단한다.

이 호스트에서는 자원 상한을 두는 실행 도구를 명령 앞에 붙인다. 도구는 저장소 밖의 `/home/cosmosapjw/.claude/plugins/data/statsclaw-synced/workspace/vigilode/runs/vigilode-s25-20261231/bin/`에 있다.

- `lim <명령>`: CPU 4코어, 메모리 4500 MiB, GPU 없음, 단일 스레드 BLAS. 사용자 systemd scope를 쓰며 로그인 세션의 버스를 스스로 찾는다.
- `cargo25 <인자>`: `lim` 안에서 S25 작업트리의 cargo를 한 번에 하나만 실행한다.

이 도구가 없는 환경에서는 `lim` 없이 실행하고 `cargo25`를 `cargo`로 바꾸면 같은 작업이 된다. 검산 코드는 BLAS 스레드를 스스로 하나로 정한다.

## Rust 예제

`crates/rodas5p-integrators/examples/physics_s25`는 S25의 선택형 예제다. crate 소스와 기본 해법은 바꾸지 않는다. 첫 인자로 모드를 고른다.

- `s24-choose`: 표준 입력의 한 줄에서 `T ν M η 예산`을 f64 비트 패턴(16진수)으로 읽고, S24 차수 선택기의 답 `L path damp total` 또는 거부 문구를 한 줄로 쓴다.

~~~bash
cargo25 test --offline --locked --profile measurement -p rodas5p-integrators --example physics_s25 -- --test-threads=1
echo 4002000000000000 0 3ff0000000000000 0 3fe4d41d41d41d41 |
  cargo25 run --offline --locked --profile measurement -p rodas5p-integrators --example physics_s25 -- s24-choose
~~~

검산에서는 `lib25.example(모드, 입력들)`이 같은 명령을 부른다. `cargo25`는 어디서 불러도 S25 작업트리를 빌드한다. 그래서 다른 작업트리나 복원본의 `lib25.py`는 그 폴더에서 `cargo`를 직접 실행한다. 빌드 폴더를 정하려면 `CARGO_TARGET_DIR`을 쓴다.

## 원자료

큰 출력과 로그는 저장소 밖 `/home/cosmosapjw/vigilode-preserved/physics-s25/raw/<ID>/`에 둔다. 기록의 `raw`는 `physics-s25`를 기준으로 한 상대경로와 SHA-256이다. 게시 영수증은 같은 폴더의 `<ID>/<커밋 SHA>/push.tsv`다. 보존 폴더가 없는 곳에서는 `ledger.py`가 확인하지 못한 파일 수를 알리고 나머지만 검사한다.

## 이어서 작업하기

1. `git ls-remote origin refs/heads/research/vigilode-physics-s25`와 `git rev-parse HEAD`를 비교한다. 어긋나면 게시부터 복구한다.
2. `ledger.py --check`를 실행한다. 게시한 단계의 기록, 표, 원자료, 영수증이 해시와 맞는지 확인된다.
3. STATUS_KO.md의 다음 실험에서 시작한다. 새 단계의 `check.py`는 `lib25.save(..., previous=<직전 ID>)`로 직전 영수증을 연결한다.

## 기록 규칙

|판정|뜻|
|---|---|
|PASS_SCOPED|적어 둔 범위에서 기준을 모두 만족했다|
|PARTIAL|기준의 일부만 만족했다|
|FAIL_REPRODUCED|실패를 재현했고 반례를 남겼다|
|BLOCKED|외부 조건 때문에 판정할 수 없다|
|NOT_RUN|실행하지 않았다|

- 글에 나오는 소수와 개수, 배율은 직접 적지 않는다. result.json은 `{after.이름:.3e}` 형식의 자리표시자를 쓴다. NOTE_KO.md에는 숫자를 적되, `check.py`가 기록값이나 그 반올림과 같은지 확인한다.
- 이 숫자 검사는 자주 쓰는 표기만 찾는다. 소수, `1e-4`나 `10^-4` 꼴의 지수, 세는 말이나 단위 앞의 정수(`24조건`, `48 개`, `6MB`)가 대상이다. `L=2`와 `8차`처럼 이름에 속한 정수, 한글로 쓴 수, 목록에 없는 세는 말은 지나친다. 나머지는 작성자와 검토자가 확인한다.
- 상한으로 적는 값은 올리고 하한으로 적는 값은 내린다(`lib25.at_most`, `lib25.at_least`).
- `tests`에는 실패할 수 있는 시험만 센다. 사본을 자기 자신과 비교한 결과는 넣지 않는다.
- 반례는 `failures_ko`에 고유한 키로 남긴다. 해결한 단계가 그 키를 `resolved`에 적을 때까지 STATUS_KO.md의 열린 반례에 남는다.
- 게시한 단계의 `check.py`, 노트, 표, `result.json`은 고치지 않는다. `ledger.py --check`가 커밋과 같은지 확인한다. 공용 도구와 이 문서는 바뀔 수 있다. 앞선 서술을 바로잡을 때는 새 단계의 `corrections_ko`에 적는다.
