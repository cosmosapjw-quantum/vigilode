#!/usr/bin/env python3
"""Archive and independently recompute selected v2 measurements in a fresh output.

Historical c155d0fc reports remain immutable. A selected repair subset does not
support the previous 60-cell performance ranking or a cold/JIT comparison.
"""
from __future__ import annotations
import argparse
import collections
import json
import pathlib
from measurement_records import archive, read_rows, verify_archive


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument('--input', type=pathlib.Path, action='append', required=True)
    ap.add_argument('--references', type=pathlib.Path, required=True)
    ap.add_argument('--out', type=pathlib.Path, required=True)
    args = ap.parse_args()
    manifest = archive(args.input, args.references, args.out)
    replay = verify_archive(args.out, args.references)
    rows = [row for _, row in read_rows(args.out / 'MEASUREMENTS.jsonl.gz')]
    scopes = collections.Counter(r['timing_scope'] for r in rows)
    summary = {
        'schema': 'RDI-selected-measurement-summary-v2',
        'rows': manifest['rows'], 'dispositions': manifest['dispositions'],
        'ecosystems': manifest['ecosystems'],
        'successful_rows_verified': manifest['successful_rows_verified'],
        'timed_samples_verified': manifest['timed_samples_verified'],
        'archive_roundtrip': replay,
        'timing_scopes': dict(scopes), 'timing_authority': 'diagnostic_only',
        'unmeasured_cold_rows': sum(r.get('cold_wall_seconds') is None for r in rows),
        'unmeasured_allocation_rows': sum(r.get('alloc_calls') is None and r.get('alloc_bytes') is None for r in rows),
        'ranking_status': 'not_generated_from_bounded_repair_subset',
        'target_gate': 'reference_proxy <= target/100 and max(primary, all valid timed errors) + reference_proxy <= target',
        'non_claims': ['No global ecosystem ranking', 'No measurement of fresh-process cold/JIT latency',
                       'No unobserved allocation zero', 'No production solver adoption change'],
    }
    (args.out / 'SUMMARY.json').write_text(json.dumps(summary, indent=2) + '\n')
    lines = [
        '# 외부 adapter 수정 후 선택 측정 검증', '',
        f"전체 {manifest['rows']}행 중 성공 {manifest['successful_rows_verified']}행, timed repeat {manifest['timed_samples_verified']}개를 저장한 물리 궤적으로 재검산했다.", '',
        '성공은 종료·clock·유한성·반복 검증을 뜻한다. 정확도 목표 달성은 별도 열에 표시한다. 이 부분집합으로 60-cell 순위나 cold/JIT 성능을 추정하지 않는다.', '',
        '| Ecosystem | Case | Arm | rtol / steps | 상태 | 최대 requested 상대오차 | 달성 목표 |',
        '|---|---|---|---:|---|---:|---|',
    ]
    for row in rows:
        audit = row['independent_validation']
        error = audit.get('error_envelope_recomputed', {}).get('dense_error')
        error_text = f'{error:.9e}' if error is not None else '검증된 값 없음'
        target_text = ', '.join(f'{x:.0e}' for x in audit.get('targets_attained', [])) or '없음'
        setting = str(row.get('steps')) + ' steps' if row.get('steps') else f"{row.get('rtol', 0):.0e}"
        lines.append(f"| {row['ecosystem']} | {row['case']} | {row['arm']} | {setting} | {row['status']} | {error_text} | {target_text} |")
    lines.extend(['', '## 보존과 재검산', '',
        '`MANIFEST.json`은 원본 JSONL 전후 hash, 압축 원본, 모든 궤적 sidecar의 hash를 기록한다. `RECOMPUTATION.jsonl.gz`에는 primary와 각 timed sample의 독립 오차 계산이 들어 있다.', '',
        '물리 궤적의 content hash는 (q,n) shape와 requested clock/state의 IEEE-754 float64 little-endian bytes로 계산한다. 다른 반복이 서로 다른 bytes를 만들면 실제 variant를 보존하고 행 오차는 반복 전체의 최댓값을 취한다.', '',
        '정확도 계산은 시간별 상대 L2 오차의 최댓값이다. 초기값, 모든 requested clock, shape, finite 값, per-repeat 성공 상태, 측정 cap, median 계산과 hash를 검사하고, 저장된 압축 자료를 다시 읽어 같은 검사를 반복했다.', '',
        '## 계측 범위', '',
        '기본 solve timing은 solver setup, integration, requested physical output을 포함한다. Adapter별 추가 제외항목과 allocation scope는 각 행에 명시돼 있다. 외부 process launch, import·JIT 전체를 실제 측정한 cold lifecycle 데이터는 없다.', '',
        '알려지지 않은 allocation·work counter는 null이다. Python의 traced peak memory와 누적 allocated bytes는 같은 지표로 취급하지 않는다. 이 보고서의 timing은 공유 host에서의 diagnostic 값이다.', '',
        '기존 역사적 결과와 보고서는 c155d0fc commit에 고정되어 있으며 이번 v2 출력으로 덮어쓰지 않았다.', ''])
    (args.out / 'REPORT_KO.md').write_text('\n'.join(lines))
    print(json.dumps({k: summary[k] for k in ('rows', 'successful_rows_verified', 'timed_samples_verified', 'dispositions')}))
    return 0


if __name__ == '__main__':
    raise SystemExit(main())
