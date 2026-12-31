"""Shared helpers, schema validation, exact S24 bound math, and ledger writers for VigilODE S25."""
from __future__ import annotations

import csv
import datetime as dt
import hashlib
import json
import math
import os
import platform
import subprocess
from fractions import Fraction
from pathlib import Path
from typing import Any

BRANCH_NAME = "research/vigilode-physics-s25-agy-af567c63"
BASE_SHA = "75f81d6fe714bf58084f72ff7a03ad4576cca87e"
S24_IMPL_SHA = "1345d60e800def140f6ec0bb0e16f6f61c3e1ee8"
CONCURRENT_BRANCH_NOTE = (
    "research/vigilode-physics-s25 (e455b79138e3f093967c5feee401b07f9d18c5b3) "
    "was actively held by live session PID 1325928; isolated on "
    "research/vigilode-physics-s25-agy-af567c63."
)
BACKUP_ROOT = Path("/home/cosmosapjw/vigilode-preserved/physics-s25-agy-af567c63")
DEFAULT_CARGO_TARGET = Path(
    "/media/cosmosapjw/backup/research-backups/cosmosapjw/current/build/vigilode-s25-agy-af567c63"
)
DEFAULT_TMPDIR = Path(
    "/media/cosmosapjw/backup/research-backups/cosmosapjw/current/tmp/vigilode-s25-agy-af567c63"
)

ALLOWED_VERDICTS = {"PASS_SCOPED", "PARTIAL", "FAIL_REPRODUCED", "BLOCKED", "NOT_RUN"}
ALLOWED_CAUSES = {
    "none",
    "math",
    "model",
    "space",
    "time",
    "float",
    "implementation",
    "environment",
}

S24_EXPECTED_COUNTS = {
    "low_block.csv": 120,
    "periodic.csv": 24,
    "periodic8.csv": 24,
    "periodic_check.csv": 32,
    "polar.csv": 9,
    "positive.csv": 21,
    "pulse_check.csv": 9,
    "thomson.csv": 120,
}

REQUIRED_RESULT_KEYS = {
    "step_id",
    "title",
    "branch",
    "parent_sha",
    "prev_receipt",
    "question",
    "competing_hypotheses",
    "varied_variable",
    "fixed_inputs",
    "error_norm_and_unit",
    "decision_criterion",
    "failure_branch",
    "command",
    "environment",
    "source_sha256",
    "input_sha256",
    "raw_artifacts",
    "before",
    "after",
    "independent_oracle",
    "root_cause_class",
    "tests",
    "verdict",
    "verdict_scope",
    "next_id",
    "timestamp_utc",
}


def repo_root() -> Path:
    return Path(__file__).resolve().parents[3]


def s25_root() -> Path:
    return Path(__file__).resolve().parent


def s24_root() -> Path:
    return repo_root() / "research" / "vigilode_physics" / "20261231_s24"


def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def ensure_finite(obj: Any, path: str = "$") -> None:
    if isinstance(obj, bool) or obj is None or isinstance(obj, (int, str)):
        return
    if isinstance(obj, float):
        if not math.isfinite(obj):
            raise ValueError(f"Non-finite float at {path}: {obj!r}")
        return
    if isinstance(obj, (list, tuple)):
        for i, item in enumerate(obj):
            ensure_finite(item, f"{path}[{i}]")
        return
    if isinstance(obj, dict):
        for k, v in obj.items():
            if not isinstance(k, str):
                raise ValueError(f"Non-string JSON key at {path}: {k!r}")
            ensure_finite(v, f"{path}.{k}")
        return
    raise TypeError(f"Unsupported JSON value type at {path}: {type(obj).__name__}")


def write_json(path: Path, payload: dict[str, Any]) -> str:
    ensure_finite(payload)
    path.parent.mkdir(parents=True, exist_ok=True)
    text = json.dumps(payload, indent=2, ensure_ascii=False, allow_nan=False) + "\n"
    path.write_text(text, encoding="utf-8")
    return sha256_bytes(text.encode("utf-8"))


def write_csv(path: Path, fieldnames: list[str], rows: list[dict[str, Any]]) -> str:
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("w", newline="", encoding="utf-8") as f:
        writer = csv.DictWriter(f, fieldnames=fieldnames, lineterminator="\n")
        writer.writeheader()
        for row in rows:
            for k, v in row.items():
                if isinstance(v, float) and not math.isfinite(v):
                    raise ValueError(f"Non-finite CSV value in {path.name}:{k}={v!r}")
            writer.writerow(row)
    return sha256_file(path)


def git_head(root: Path | None = None) -> str:
    r = root or repo_root()
    return subprocess.check_output(["git", "-C", str(r), "rev-parse", "HEAD"], text=True).strip()


def git_branch(root: Path | None = None) -> str:
    r = root or repo_root()
    return subprocess.check_output(
        ["git", "-C", str(r), "branch", "--show-current"], text=True
    ).strip()


def prev_receipt_info(prev_id: str, prev_sha: str) -> dict[str, Any]:
    push_tsv = BACKUP_ROOT / prev_id / prev_sha / "push.tsv"
    if not push_tsv.is_file():
        return {"step_id": prev_id, "sha": prev_sha, "push_tsv": str(push_tsv), "present": False}
    text = push_tsv.read_text(encoding="utf-8").strip()
    return {
        "step_id": prev_id,
        "sha": prev_sha,
        "push_tsv": str(push_tsv),
        "present": True,
        "push_tsv_sha256": sha256_file(push_tsv),
        "push_tsv_line": text,
    }


def collect_env_snapshot() -> dict[str, Any]:
    def _cmd(args: list[str]) -> str:
        try:
            return subprocess.check_output(args, text=True, stderr=subprocess.DEVNULL).strip()
        except (OSError, subprocess.SubprocessError):
            return "unavailable"

    stat = os.statvfs("/")
    nvme_free = stat.f_bavail * stat.f_frsize
    hdd_path = Path("/media/cosmosapjw/backup")
    hdd_free = None
    if hdd_path.exists():
        hs = os.statvfs(hdd_path)
        hdd_free = hs.f_bavail * hs.f_frsize
    return {
        "python": platform.python_version(),
        "platform": platform.platform(),
        "rustc_version": _cmd(["rustc", "+stable", "-V"]),
        "nvme_free_bytes": nvme_free,
        "hdd_free_bytes": hdd_free,
        "threads": {
            "CARGO_BUILD_JOBS": os.environ.get("CARGO_BUILD_JOBS", "3"),
            "OMP_NUM_THREADS": os.environ.get("OMP_NUM_THREADS", "1"),
            "OPENBLAS_NUM_THREADS": os.environ.get("OPENBLAS_NUM_THREADS", "1"),
            "RAYON_NUM_THREADS": os.environ.get("RAYON_NUM_THREADS", "1"),
        },
        "cargo_target_dir": os.environ.get("CARGO_TARGET_DIR", str(DEFAULT_CARGO_TARGET)),
        "tmpdir": os.environ.get("TMPDIR", str(DEFAULT_TMPDIR)),
    }


def exact_b_l(l: int) -> Fraction:
    """Exact rational B_L = prod_{j=2}^L (j+1)^2 / ((2j+1)(2j+3))."""
    if l < 2:
        raise ValueError(f"Expected l >= 2, got {l}")
    acc = Fraction(1, 1)
    for j in range(2, l + 1):
        acc *= Fraction((j + 1) * (j + 1), (2 * j + 1) * (2 * j + 3))
    return acc


def exact_thomson_terms(t: float, nu: float, norm0: float, l: int) -> tuple[Fraction, Fraction | None]:
    """Exact dyadic-rational (path_term, damp_term) for IEEE-754 inputs at order l >= 2."""
    for name, v in (("t", t), ("nu", nu), ("norm0", norm0)):
        if not math.isfinite(v) or v < 0.0:
            raise ValueError(f"{name} must be finite and nonnegative: {v!r}")
    if l < 2:
        raise ValueError(f"l must be >= 2, got {l}")
    tf = Fraction(t)
    nuf = Fraction(nu)
    mf = Fraction(norm0)
    r = l - 1
    bl = exact_b_l(l)
    path_term = mf * bl * (tf ** (2 * r)) / math.factorial(2 * r)
    if nuf == 0:
        damp_term: Fraction | None = None
    else:
        damp_term = mf * bl * tf / (nuf ** (2 * r - 1))
    return path_term, damp_term


def exact_thomson_total(
    t: float, nu: float, norm0: float, missing: float, l: int
) -> tuple[Fraction, Fraction, Fraction | None]:
    """Exact dyadic-rational (total_bound, path_term, damp_term) at order l."""
    if not math.isfinite(missing) or missing < 0.0:
        raise ValueError(f"missing must be finite and nonnegative: {missing!r}")
    path_term, damp_term = exact_thomson_terms(t, nu, norm0, l)
    tail = path_term if damp_term is None else min(path_term, damp_term)
    return Fraction(missing) + tail, path_term, damp_term


def exact_first_order(
    t: float, nu: float, norm0: float, missing: float, budget: float, max_l: int = 64
) -> tuple[int | None, Fraction | None]:
    """First L in [2, max_l] satisfying exact_thomson_total <= Fraction(budget)."""
    bf = Fraction(budget)
    for l in range(2, max_l + 1):
        tot, _, _ = exact_thomson_total(t, nu, norm0, missing, l)
        if tot <= bf:
            return l, tot
    return None, None


def verify_s24_results(s24_dir: Path | None = None) -> dict[str, Any]:
    """Verify S24 SHA256SUMS, 8 CSV table counts, and metrics.json reference values."""
    d = s24_dir or s24_root()
    res = d / "results"
    sums_path = res / "SHA256SUMS"
    checked_files: dict[str, str] = {}
    for line in sums_path.read_text(encoding="utf-8").splitlines():
        line = line.strip()
        if not line:
            continue
        expected, rel = line.split(None, 1)
        fp = d / rel
        actual = sha256_file(fp)
        if actual != expected:
            raise ValueError(f"S24 SHA256 mismatch for {rel}: expected {expected}, got {actual}")
        checked_files[rel] = actual

    counts: dict[str, int] = {}
    for name, expected_n in S24_EXPECTED_COUNTS.items():
        with (res / name).open("r", encoding="utf-8") as f:
            n_rows = sum(1 for _ in csv.DictReader(f))
        if n_rows != expected_n:
            raise ValueError(f"S24 table {name} row count mismatch: {n_rows} != {expected_n}")
        counts[name] = n_rows

    metrics = json.loads((res / "metrics.json").read_text(encoding="utf-8"))
    ensure_finite(metrics)
    return {
        "sha256_files_verified": len(checked_files),
        "checked_files": checked_files,
        "table_counts": counts,
        "metrics": metrics,
    }


def physics_s25_env() -> dict[str, str]:
    env = os.environ.copy()
    env["CARGO_BUILD_JOBS"] = "3"
    env["OMP_NUM_THREADS"] = "1"
    env["OPENBLAS_NUM_THREADS"] = "1"
    env["RAYON_NUM_THREADS"] = "1"
    env["MKL_NUM_THREADS"] = "1"
    env["NUMEXPR_NUM_THREADS"] = "1"
    env["PYTHONDONTWRITEBYTECODE"] = "1"
    env["CARGO_INCREMENTAL"] = "0"
    env["CARGO_TARGET_DIR"] = str(DEFAULT_CARGO_TARGET)
    env["TMPDIR"] = str(DEFAULT_TMPDIR)
    return env


def physics_s25_binary() -> Path:
    return DEFAULT_CARGO_TARGET / "measurement" / "examples" / "physics_s25"


def build_physics_s25() -> Path:
    root = repo_root()
    DEFAULT_CARGO_TARGET.mkdir(parents=True, exist_ok=True)
    DEFAULT_TMPDIR.mkdir(parents=True, exist_ok=True)
    cmd = [
        "git",
        "research",
        "cargo",
        "build",
        "--offline",
        "--locked",
        "--profile",
        "measurement",
        "-p",
        "rodas5p-integrators",
        "--example",
        "physics_s25",
    ]
    subprocess.run(cmd, cwd=root, env=physics_s25_env(), check=True)
    bin_path = physics_s25_binary()
    if not bin_path.is_file():
        raise FileNotFoundError(f"Expected binary missing: {bin_path}")
    return bin_path


def run_physics_s25(subcommand: str, args: list[str] | None = None, stdin_text: str | None = None) -> str:
    bin_path = physics_s25_binary()
    if not bin_path.is_file():
        build_physics_s25()
    cmd = [str(bin_path), subcommand, *(args or [])]
    proc = subprocess.run(
        cmd,
        cwd=repo_root(),
        env=physics_s25_env(),
        input=stdin_text,
        text=True,
        capture_output=True,
        check=True,
    )
    return proc.stdout


def save_raw(step_id: str, filename: str, content: str | bytes) -> dict[str, Any]:
    out_dir = BACKUP_ROOT / "raw" / step_id
    out_dir.mkdir(parents=True, exist_ok=True)
    out_path = out_dir / filename
    data = content.encode("utf-8") if isinstance(content, str) else content
    out_path.write_bytes(data)
    return {
        "path": str(out_path),
        "rel_from_backup": f"raw/{step_id}/{filename}",
        "bytes": len(data),
        "sha256": sha256_bytes(data),
    }


def validate_result_json(payload: dict[str, Any]) -> None:
    missing = REQUIRED_RESULT_KEYS - set(payload.keys())
    if missing:
        raise ValueError(f"result.json missing keys: {sorted(missing)}")
    if payload["verdict"] not in ALLOWED_VERDICTS:
        raise ValueError(f"Invalid verdict: {payload['verdict']!r}")
    if payload["root_cause_class"] not in ALLOWED_CAUSES:
        raise ValueError(f"Invalid root_cause_class: {payload['root_cause_class']!r}")
    ensure_finite(payload)


def write_result_json(step_id: str, payload: dict[str, Any]) -> Path:
    payload = dict(payload)
    payload.setdefault("step_id", step_id)
    payload.setdefault("branch", BRANCH_NAME)
    payload.setdefault(
        "timestamp_utc", dt.datetime.now(dt.timezone.utc).replace(microsecond=0).isoformat()
    )
    validate_result_json(payload)
    out_path = s25_root() / "steps" / step_id / "result.json"
    write_json(out_path, payload)
    return out_path


def update_status_ko(
    *,
    current_id: str,
    best_summary: str,
    delta_vs_prev: str,
    valid_scope: str,
    rejected_hypotheses: str,
    next_id: str,
    next_command: str,
    history_entry: str,
) -> Path:
    status_path = s25_root() / "STATUS_KO.md"
    history_marker = "## 누적 이력 (Append-only)\n"
    prior_history = ""
    if status_path.is_file():
        old = status_path.read_text(encoding="utf-8")
        if history_marker in old:
            prior_history = old.split(history_marker, 1)[1].strip()
    lines = [history_entry.strip()]
    if prior_history:
        lines.append(prior_history)
    body = f"""# VigilODE S25 상태 원장 (STATUS_KO)

- 브랜치: `{BRANCH_NAME}`
- 작업트리: `{repo_root()}`
- 기준 S24 SHA: `{BASE_SHA}` (구현 `{S24_IMPL_SHA}`)
- 동시 세션 격리: {CONCURRENT_BRANCH_NOTE}
- 최근 완료 단계: `{current_id}`
- 현재 최선 결과: {best_summary}
- 직전값 대비 변화: {delta_vs_prev}
- 유효범위: {valid_scope}
- 폐기한 가설: {rejected_hypotheses}
- 다음 한 가지 실험: `{next_id}`
- 다음 실행 명령:
  ```bash
  {next_command}
  ```
- 공식 릴리스 상태: `HOLD` (기본 솔버·기존 S24·원본 BRR·holdout 미변경)

{history_marker}
{chr(10).join(lines)}
"""
    status_path.write_text(body, encoding="utf-8")
    return status_path
