"""SQLite WAL provenance, candidate/job separation, lineage, permanent rejection log,
evaluator-version isolation, and shard resume store (`AS04`)."""

from __future__ import annotations

import datetime as dt
import json
from pathlib import Path
import sqlite3
from typing import Any

from .canonicalize import canonical_json

SCHEMA_SQL = """
PRAGMA journal_mode=WAL;
PRAGMA foreign_keys=ON;

CREATE TABLE IF NOT EXISTS candidates (
    candidate_id TEXT PRIMARY KEY,
    mode TEXT NOT NULL,
    stage_family TEXT NOT NULL,
    mutation_operator TEXT NOT NULL,
    generation INTEGER NOT NULL,
    seed INTEGER NOT NULL,
    spec_json TEXT NOT NULL,
    canonical_semantics_json TEXT NOT NULL,
    created_utc TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS lineage (
    child_id TEXT NOT NULL,
    parent_id TEXT NOT NULL,
    mutation_operator TEXT NOT NULL,
    PRIMARY KEY (child_id, parent_id)
);

CREATE TABLE IF NOT EXISTS evaluations (
    job_id TEXT PRIMARY KEY,
    candidate_id TEXT NOT NULL,
    evaluator_version TEXT NOT NULL,
    execution_route TEXT NOT NULL,
    source_sha TEXT NOT NULL,
    binary_sha TEXT NOT NULL,
    suite_sha TEXT NOT NULL,
    rustc_version TEXT NOT NULL,
    cpu_id TEXT NOT NULL,
    disposition TEXT NOT NULL,
    false_success INTEGER NOT NULL,
    passed_hard_gates INTEGER NOT NULL,
    exact_screen_json TEXT,
    stability_json TEXT,
    metrics_json TEXT NOT NULL,
    raw_json TEXT NOT NULL,
    created_utc TEXT NOT NULL,
    FOREIGN KEY (candidate_id) REFERENCES candidates(candidate_id)
);

CREATE TABLE IF NOT EXISTS rejections (
    rejection_id INTEGER PRIMARY KEY AUTOINCREMENT,
    candidate_id TEXT NOT NULL,
    job_id TEXT,
    evaluator_version TEXT NOT NULL,
    stage TEXT NOT NULL,
    reason_code TEXT NOT NULL,
    detail_json TEXT NOT NULL,
    created_utc TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS shard_checkpoints (
    stream TEXT NOT NULL,
    shards INTEGER NOT NULL,
    shard_id INTEGER NOT NULL,
    cursor INTEGER NOT NULL,
    end_index INTEGER NOT NULL,
    seed INTEGER NOT NULL,
    generator_version TEXT NOT NULL,
    checksum TEXT NOT NULL,
    status TEXT NOT NULL,
    summary_json TEXT NOT NULL,
    updated_utc TEXT NOT NULL,
    PRIMARY KEY (stream, shards, shard_id)
);

CREATE TABLE IF NOT EXISTS autosim_native_runs (
    run_id TEXT PRIMARY KEY,
    mode TEXT NOT NULL,
    job_dir TEXT NOT NULL,
    kb_path TEXT NOT NULL,
    kb_sha256 TEXT NOT NULL,
    bwrap_verified INTEGER NOT NULL,
    iterations INTEGER NOT NULL,
    admitted_count INTEGER NOT NULL,
    summary_json TEXT NOT NULL,
    created_utc TEXT NOT NULL
);
"""


def utc_now() -> str:
    return dt.datetime.now(dt.timezone.utc).isoformat()


class ProvenanceStore:
    def __init__(self, db_path: Path):
        self.db_path = Path(db_path)
        self.db_path.parent.mkdir(parents=True, exist_ok=True)
        self.conn = sqlite3.connect(str(self.db_path))
        self.conn.executescript(SCHEMA_SQL)
        self.conn.commit()

    def close(self) -> None:
        self.conn.close()

    def register_candidate(
        self,
        cand_dict: dict[str, Any],
        canonical_sem: dict[str, Any],
        generation: int = 0,
    ) -> bool:
        """Insert candidate if unseen; returns True if newly inserted, False if duplicate."""
        cid = cand_dict["candidate_id"]
        cur = self.conn.execute("SELECT 1 FROM candidates WHERE candidate_id=?", (cid,))
        if cur.fetchone() is not None:
            return False
        now = utc_now()
        self.conn.execute(
            """INSERT INTO candidates(candidate_id, mode, stage_family, mutation_operator,
               generation, seed, spec_json, canonical_semantics_json, created_utc)
               VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)""",
            (
                cid,
                cand_dict["mode"],
                cand_dict["stage_family"],
                cand_dict.get("mutation_operator", "seed"),
                int(generation),
                int(cand_dict.get("seed", 0)),
                canonical_json(cand_dict),
                canonical_json(canonical_sem),
                now,
            ),
        )
        for pid in cand_dict.get("parent_ids", []):
            self.conn.execute(
                """INSERT OR IGNORE INTO lineage(child_id, parent_id, mutation_operator)
                   VALUES (?, ?, ?)""",
                (cid, pid, cand_dict.get("mutation_operator", "mutation")),
            )
        self.conn.commit()
        return True

    def has_evaluation(self, cid, evaluator_version, execution_route, *, context=None):
        sql = """SELECT job_id, disposition, passed_hard_gates, metrics_json, raw_json
                 FROM evaluations WHERE candidate_id=? AND evaluator_version=? AND execution_route=?"""
        args = (cid, evaluator_version, execution_route)
        if context is not None:
            sql += """ AND source_sha=? AND binary_sha=? AND suite_sha=? AND rustc_version=? AND cpu_id=?
                       AND disposition NOT IN ('BUDGET_CAPPED','TIMEOUT','EXECUTION_FAILURE')"""
            args += context
        row = self.conn.execute(sql + " ORDER BY rowid DESC LIMIT 1", args).fetchone()
        if row is None:
            return None
        return {
            "job_id": row[0],
            "disposition": row[1],
            "passed_hard_gates": bool(row[2]),
            "metrics": json.loads(row[3]),
            "raw": json.loads(row[4]),
        }

    def record_evaluation(
        self,
        *,
        job_id_str: str,
        candidate_id: str,
        evaluator_version: str,
        execution_route: str,
        source_sha: str,
        binary_sha: str,
        suite_sha: str,
        rustc_version: str,
        cpu_id: str,
        disposition: str,
        false_success: bool,
        passed_hard_gates: bool,
        exact_screen: dict[str, Any] | None,
        stability: dict[str, Any] | None,
        metrics: dict[str, Any],
        raw: dict[str, Any],
    ) -> None:
        self.conn.execute(
            """INSERT OR REPLACE INTO evaluations(
               job_id, candidate_id, evaluator_version, execution_route,
               source_sha, binary_sha, suite_sha, rustc_version, cpu_id,
               disposition, false_success, passed_hard_gates,
               exact_screen_json, stability_json, metrics_json, raw_json, created_utc)
               VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)""",
            (
                job_id_str,
                candidate_id,
                evaluator_version,
                execution_route,
                source_sha,
                binary_sha,
                suite_sha,
                rustc_version,
                cpu_id,
                disposition,
                int(bool(false_success)),
                int(bool(passed_hard_gates)),
                canonical_json(exact_screen) if exact_screen is not None else None,
                canonical_json(stability) if stability is not None else None,
                canonical_json(metrics),
                canonical_json(raw),
                utc_now(),
            ),
        )
        self.conn.commit()

    def record_rejection(
        self,
        *,
        candidate_id: str,
        job_id_str: str | None,
        evaluator_version: str,
        stage: str,
        reason_code: str,
        detail: dict[str, Any],
    ) -> None:
        self.conn.execute(
            """INSERT INTO rejections(candidate_id, job_id, evaluator_version, stage, reason_code, detail_json, created_utc)
               VALUES (?, ?, ?, ?, ?, ?, ?)""",
            (
                candidate_id,
                job_id_str,
                evaluator_version,
                stage,
                reason_code,
                canonical_json(detail),
                utc_now(),
            ),
        )
        self.conn.commit()

    def save_shard_checkpoint(
        self,
        *,
        stream: str,
        shards: int,
        shard_id: int,
        cursor: int,
        end_index: int,
        seed: int,
        generator_version: str,
        checksum: str,
        status: str,
        summary: dict[str, Any],
    ) -> None:
        self.conn.execute(
            """INSERT OR REPLACE INTO shard_checkpoints(
               stream, shards, shard_id, cursor, end_index, seed, generator_version,
               checksum, status, summary_json, updated_utc)
               VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)""",
            (
                stream,
                shards,
                shard_id,
                cursor,
                end_index,
                seed,
                generator_version,
                checksum,
                status,
                canonical_json(summary),
                utc_now(),
            ),
        )
        self.conn.commit()

    def record_autosim_native_run(
        self,
        *,
        run_id: str,
        mode: str,
        job_dir: str,
        kb_path: str,
        kb_sha256: str,
        bwrap_verified: bool,
        iterations: int,
        admitted_count: int,
        summary: dict[str, Any],
    ) -> None:
        self.conn.execute(
            """INSERT OR REPLACE INTO autosim_native_runs(
               run_id, mode, job_dir, kb_path, kb_sha256, bwrap_verified,
               iterations, admitted_count, summary_json, created_utc)
               VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)""",
            (
                run_id,
                mode,
                job_dir,
                kb_path,
                kb_sha256,
                int(bool(bwrap_verified)),
                int(iterations),
                int(admitted_count),
                canonical_json(summary),
                utc_now(),
            ),
        )
        self.conn.commit()

    def integrity_check(self) -> bool:
        return self.conn.execute("PRAGMA integrity_check").fetchone() == ("ok",)

    def counts_by_disposition(self, evaluator_version: str | None = None) -> dict[str, int]:
        if evaluator_version:
            rows = self.conn.execute(
                "SELECT disposition, COUNT(*) FROM evaluations WHERE evaluator_version=? GROUP BY disposition",
                (evaluator_version,),
            ).fetchall()
        else:
            rows = self.conn.execute(
                "SELECT disposition, COUNT(*) FROM evaluations GROUP BY disposition"
            ).fetchall()
        return {k: int(v) for k, v in rows}

    def all_evaluations(self, evaluator_version: str | None = None) -> list[dict[str, Any]]:
        if evaluator_version:
            rows = self.conn.execute(
                """SELECT e.job_id, e.candidate_id, c.mode, c.stage_family, c.mutation_operator,
                          c.generation, e.evaluator_version, e.execution_route, e.disposition,
                          e.false_success, e.passed_hard_gates, e.metrics_json, c.spec_json, e.source_sha, e.binary_sha, e.suite_sha, e.rustc_version, e.cpu_id
                   FROM evaluations e JOIN candidates c ON e.candidate_id = c.candidate_id
                   WHERE e.evaluator_version=? ORDER BY e.rowid""",
                (evaluator_version,),
            ).fetchall()
        else:
            rows = self.conn.execute(
                """SELECT e.job_id, e.candidate_id, c.mode, c.stage_family, c.mutation_operator,
                          c.generation, e.evaluator_version, e.execution_route, e.disposition,
                          e.false_success, e.passed_hard_gates, e.metrics_json, c.spec_json, e.source_sha, e.binary_sha, e.suite_sha, e.rustc_version, e.cpu_id
                   FROM evaluations e JOIN candidates c ON e.candidate_id = c.candidate_id
                   ORDER BY e.rowid"""
            ).fetchall()
        out = []
        for r in rows:
            out.append(
                {
                    "job_id": r[0],
                    "candidate_id": r[1],
                    "mode": r[2],
                    "stage_family": r[3],
                    "mutation_operator": r[4],
                    "generation": r[5],
                    "evaluator_version": r[6],
                    "execution_route": r[7],
                    "disposition": r[8],
                    "false_success": bool(r[9]),
                    "passed_hard_gates": bool(r[10]),
                    "metrics": json.loads(r[11]),
                    "spec": json.loads(r[12]),
                    "source_sha": r[13],
                    "binary_sha": r[14],
                    "suite_sha": r[15],
                    "rustc_version": r[16],
                    "cpu_id": r[17],
                }
            )
        return out

    def all_rejections(self) -> list[dict[str, Any]]:
        rows = self.conn.execute(
            """SELECT rejection_id, candidate_id, job_id, evaluator_version, stage, reason_code, detail_json, created_utc
               FROM rejections ORDER BY rejection_id"""
        ).fetchall()
        return [
            {
                "rejection_id": r[0],
                "candidate_id": r[1],
                "job_id": r[2],
                "evaluator_version": r[3],
                "stage": r[4],
                "reason_code": r[5],
                "detail": json.loads(r[6]),
                "created_utc": r[7],
            }
            for r in rows
        ]

    def lineage_edges(self) -> list[dict[str, str]]:
        rows = self.conn.execute(
            "SELECT child_id, parent_id, mutation_operator FROM lineage ORDER BY rowid"
        ).fetchall()
        return [{"child_id": r[0], "parent_id": r[1], "mutation_operator": r[2]} for r in rows]
