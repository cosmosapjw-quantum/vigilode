# 96-cell corpus 수치 결론 독립 검토

2026-12-04. 새 실행이나 source 변경 없이 최종 `corpus/RESULTS.json`, `manifest.json`, `PLAN.json`, 96개 native stdout 및 stderr, frozen `research/vigilode_rdi/V2/REFERENCES.json`을 읽어 한 번 재계산했다. **보고된 제한된 수치 결론에 blocker는 없다.**

## Identity와 직접 확인 범위

- RESULTS SHA-256: `fdb11aa0cc36ae6200a31d0616ed0c036b4cbebc3c7eef1bcfc76aded3dc88a9`.
- Manifest SHA-256: `e10a8eea20e8dfb38472982a75345a3b3f7ce46b7185f381e822bf6b6ae06be4`.
- 실행 binary SHA-256: `dd69a2b723ac67ddd7ca069638bb7aa8f3a20bc5dcfb843b94b034d73f7a5528`; 현재 binary bytes와 직접 대조했다.
- 96개 unique cells, raw stdout/stderr 192개 파일의 SHA-256을 직접 확인했다. Manifest는 1,250개 declared inputs의 before/after hash 불변을 기록한다. 이 review에서 1,250개 source 파일 전체를 별도로 재해시한 것은 아니다.
- 모든 cell이 process exit0/native success이며, requested states가 finite이고 12개 actual physical output times가 frozen reference clocks와 같았다. Initial states도 reference initial과 일치했다.
- 각 output의 relative L2 error를 raw states와 reference states에서 다시 계산했다. 분모는 `max(norm(reference),1e-30)`이며 모든 per-time error가 RESULTS의 float 값과 정확히 일치했다. Interior error는 처음·마지막 requested endpoint를 제외한 최대다.

## 재확인한 수치

| 항목 | 독립 확인 결과 |
|---|---|
| ARK43 full vs sampled | 24/24 pairs의 모든 requested state bits, work counters, accepted/rejected/attempt counts 동일 |
| ARK548 cubic vs quartic | 24/24 pairs의 마지막 endpoint bits와 accepted/rejected/attempt counts 동일 |
| Interior accuracy | 21 cells 개선, 3 cells 회귀; 회귀는 모두 H03의 세 tolerance |
| 최대 개선 | H01, nominal rtol1e-8: 6.688417340378454e-7 → 1.6523523789993963e-8, **40.4781536032206배** |

H03의 quartic/cubic interior-error 비율은 다음과 같다.

| nominal rtol | error ratio | 악화율 | absolute error 차이 |
|---|---:|---:|---:|
| 1e-4 | 1.0013252533125376 | 0.1325253% | 4.590430175489043e-7 |
| 1e-6 | 1.0378667614589867 | 3.7866761% | 1.2287606302659875e-7 |
| 1e-8 | 1.063223831243863 | 6.3223831% | 1.922220965508987e-9 |

세 회귀의 error 차이는 H03 reference disagreement proxy의 약 690,089배, 184,722배, 2,890배다. 따라서 이를 단순 reference floor로 제외할 수 없다. Proxy는 엄밀한 enclosure가 아니므로 이 배수 자체를 엄밀한 오류 인증으로 해석해서도 안 된다. 같은 여덟 문제를 세 tolerance에서 반복한 24 cells이므로 21개를 서로 독립적인 문제 표본으로 세지 않는다.

## IMEX-1 저장량의 정확한 범위

n=8192, rtol1e-8, accepted22, requested12의 raw statistics를 확인했다.

- Full accepted-history payload capacity: **8,519,952 bytes**; initialized history payload는5,832,888 bytes.
- Sampled requested-output f64 capacity: **786,528 bytes** = states786,432 + times96.
- Sampled temporary coefficient scratch: **196,608 bytes** = 3×8192×8.
- Sampled row metadata capacity: **288 bytes**.

이것은 각 owned buffer의 accounting이며 **RSS나 whole API total memory가 아니다**. Full path의 별도 requested-output arrays, endpoint collector, shared solver workspace, allocator overhead, consumer/serialization copies 등은 full-history capacity에 포함되지 않는다. Sampled scratch는 반환 전에 해제된다. 따라서 이 수치로 process RSS 감소율이나 전체 API peak-memory 감소율을 계산하지 않는다.

## 해석 제한

1. Corpus raw에는 sampled 및 ARK548의 전체 attempted time/shift trace가 없다. 여기서 직접 확인한 것은 **mesh counts 동일**이다. 전체 mesh trace equality의 증거는 별도 native unit tests이며, corpus96개에서 모든 mesh bits를 직접 비교했다고 쓰면 안 된다.
2. 96 success는 실행·출력 계약의 성공이다. 모든 cell이 nominal rtol만큼 실제 global error를 달성했다거나 G0를 통과했다는 뜻이 아니다.
3. 21-cell 개선은 이번 frozen corpus 결과다. Stiff-uniform accuracy, 모든 문제에서의 개선, 자동 default promotion을 지지하지 않는다. H03 회귀는 유지해야 한다.
4. Single-run timing은 진단 자료이며 speed ranking의 근거로 쓰지 않는다. 이번 review는 timing 재시험이나 선택적 추가 실험을 하지 않았다.

기존 source, raw 결과, RESULTS, manifest, 앞선 검토 문서는 수정하지 않았다. 이 파일만 추가했다.
