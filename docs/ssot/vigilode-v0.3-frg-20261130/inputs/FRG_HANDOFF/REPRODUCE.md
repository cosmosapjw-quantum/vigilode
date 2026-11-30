# 정확 검산의 재현

이 패키지의 계산은 세 개의 독립 script로 수행한 exact rational/symbolic checks다. 일반 명제의 증명은 주 전달서와 수학 note에 있다. 아래 실행은 그 유한 예제와 항등식을 재현하며 VigilODE의 Rust 구현이나 floating-point 수렴을 테스트하지 않는다.

## 환경

기록된 실행은 Python 3.12.14, SymPy 1.14.0을 사용했다. 의존성은 최상위 requirements.txt에 고정되어 있다. Wolfram 재계산은 선택 사항이며 Python 결과 재현에 필요하지 않다.

## 기록을 보존한 채 재현하기

ZIP을 푼 최상위 폴더에서 다음을 실행한다. 기존 result와 manifest를 덮어쓰지 않도록 새 임시 폴더에 세 script만 복사하고 실행한다. 이 명령 블록은 재현용 안내이며, 원래 실행의 transcript는 아니다.

~~~bash
python3 - <<'PY'
from pathlib import Path
import json
import shutil
import subprocess
import sys
import tempfile

source = Path.cwd()
target = Path(tempfile.mkdtemp(prefix="vigilode-frg-reproduce-"))
jobs = [
    ("VIGILODE_FRG_exact_checks.py", "VIGILODE_FRG_exact_checks.py"),
    ("work/global_defects_exact.py", "global_defects_exact.py"),
    ("work/algebra_connection_checks.py", "algebra_connection_checks.py"),
]
for old, new in jobs:
    shutil.copyfile(source / old, target / new)

commands = [
    [sys.executable, "VIGILODE_FRG_exact_checks.py", "root_result.json"],
    [sys.executable, "global_defects_exact.py"],
    [sys.executable, "algebra_connection_checks.py"],
]
for command in commands:
    subprocess.run(command, cwd=target, check=True)

result_files = [
    "root_result.json",
    "work/global_defects_run/result.json",
    "algebra_connection_checks.json",
]
results = [json.loads((target / name).read_text()) for name in result_files]
assert all(x["status"].lower() in ("pass", "passed") for x in results)
assert [x["assertions"] for x in results] == [31, 22, 114]
print(json.dumps({
    "output_directory": str(target),
    "assertions": sum(x["assertions"] for x in results),
    "status": "specified exact checks passed"
}, indent=2))
PY
~~~

167개에는 행렬 entry별 assertion이 포함된다. 총수를 독립적인 정리나 solver 실험의 개수로 읽지 않는다. 다른 Python/SymPy 버전에서 표현식의 문자열이나 JSON formatting이 달라질 수 있으므로, 재실행 결과의 byte hash를 원본 결과와 같다고 요구하는 대신 각 exact assertion의 성립을 확인한다.

## 원래 실행 기록

- work/global_defects_run/manifest.json: Mathbox v2 runner의 실제 completed run, 22개 assertion, exit 0.
- evidence/root_exact_run/manifest.json: Mathbox v2 runner의 실제 completed run, 31개 assertion, exit 0.
- work/algebra_connection_checks.json: constructor가 native command로 실행한 114개 assertion 결과. 해당 실행의 cwd, command, exit 0과 stdout 미보존 사실은 VIGILODE_FRG_EXACT_RESULTS.json에 기록했다. 사후에 Mathbox manifest를 만들어 붙이지 않았다.
- evidence/wolfram/verification_initial.wl, initial_response.json: 최초 별도 CAS 계산과 free-symbol diagnostic을 포함한 원 응답.
- evidence/wolfram/verification_final.wl, final_response.json: 불필요한 자유 심벌을 제거한 후속 원 계산과 경고 없는 응답. 수학적 주장을 변경한 계산이 아니다.

## Identity와 적용 범위

MANIFEST.sha256은 패키지 파일의 byte identity를 기록한다. Linux에서 파일 손상 여부는 다음으로 확인할 수 있다.

~~~bash
sha256sum --check MANIFEST.sha256
~~~

SHA-256 일치는 수학적 정확성, 코드의 물리적 의미 또는 derivative/inverse-gain witness의 유효성을 증명하지 않는다.

원 연구 입력 세 개는 inputs/에, 읽은 프로젝트 소스 15개와 remote ref evidence는 evidence/current_sources/에 있다. 이 스냅샷은 source mapping의 근거이며, 빌드 가능한 VigilODE checkout을 대신하지 않는다. 실제 프로젝트 구현·테스트·벤치마크는 수행하지 않았다.

