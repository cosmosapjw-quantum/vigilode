# 실제 cache campaign 비용 결과 — 2026-12-06

실제 보존된 5개 AB/BA block을 읽어 요약했다. 새 timing, Cargo, solver 변경, 재측정은 수행하지 않았다. 14회 실행은 모두 완료되었으며 전체 campaign wall time은 7.875810585초다.

## 통계와 전체 결과

각 cell과 block에서 세 technical repetition의 log(T_baseline/T_candidate)의 median을 구하고, 다섯 block median의 exponential을 S로 정의했다. S>1이면 해당 정의에서 candidate 시간이 작고, S<1이면 크다. 독립 단위는 5개 block이며 15개 반복으로 부풀리지 않는다.

48 cell의 S 범위는 **0.794554199421–1.067267880438**다. S>1은 34개, S<1은 14개다. 48 cell의 단순 descriptive median은 1.012199148042이며, 서로 다른 문제·API 조건을 합친 speedup 추정량이나 통계적 우월성 판정이 아니다.

| Route | m | Cell 수 | S 최솟값 | S 최댓값 | Descriptive median | S>1 / S<1 |
|---|---:|---:|---:|---:|---:|---:|
| C2 | 0 | 8 | 0.940879336 | 1.019735037 | 1.001854102 | 4 / 4 |
| C2 | 1 | 8 | 0.973497157 | 1.033619479 | 0.994147409 | 3 / 5 |
| C2 | 16 | 8 | 0.849057615 | 1.067267880 | 1.021087000 | 6 / 2 |
| C3 | 0 | 8 | 0.995921221 | 1.052245338 | 1.019195394 | 7 / 1 |
| C3 | 1 | 8 | 0.794554199 | 1.037821717 | 1.008200551 | 6 / 2 |
| C3 | 16 | 8 | 1.009798902 | 1.052219070 | 1.032352479 | 8 / 0 |

전체 route 범위와 m별 범위, 48개 cell의 원래 S·block extrema·log ratio는 COST_RESULT.json에 모두 남겼다.

## 불리한 cell을 포함한 판정

최솟값은 C3, n=32, m=1, lift on, reused workspace의 S=0.794554199421다. 이에 대응하는 candidate/baseline 시간비는 1.258567383734, 즉 약 25.8567% 증가다. 다섯 block의 S 범위도 0.607303524625–0.989106088373로 모두 1보다 작았다.

C2, n=32, m=16, lift off, fresh workspace도 S=0.849057615007로, 해당 시간비 기준 약 17.7776% 증가했다. 그 block 범위는 0.633823867017–1.031849199188다. 이 불리한 결과를 삭제하거나 재측정하지 않았다.

최댓값은 C2, n=128, m=16, lift off, reused workspace의 S=1.067267880438이고 block 범위는 0.986243615473–1.297609829532다. C3의 m=16 cell 8개는 모두 S>1이었지만, 전체 grid는 명백히 혼재한다. row arithmetic 감소가 전체 elapsed time 개선을 보장한다는 주장은 이 자료로 성립하지 않는다. 원인별 비용 분해나 일반적 우월성도 추론하지 않는다.

## 동일한 의미 출력의 범위

720개 timing record 쌍과 warmup/allocation의 96개 control record 쌍, 총 816개 쌍을 확인했다. final_time_bits, final_state_bits, requested_times_bits, sample_bits는 저장된 u64 bit pattern이 모두 같다. complete, WorkCounters debug 문자열, 전체 stats와 named analytic error도 동일하다. stats/error의 JSON float는 packed binary64로 비교해 signed zero를 포함한 bit 차이까지 검사했고, 배열 길이·자료형도 함께 비교했다. timing·allocation·arm label·source identity가 같다는 뜻은 아니다.

## 전체 48개 allocation cell

별도 allocator binary의 baseline/candidate 48쌍을 모두 확인했다. fresh workspace 24 cell 모두 setup alloc_zeroed_calls가 정확히 1 증가하고 allocated_requested_bytes가 정확히 24n 증가했다: n=32는 +768 bytes, n=128은 +3,072 bytes다. 나머지 setup counter 차이는 모두 0이다.

reused workspace 24 cell의 setup은 양쪽 모두 null이며, 새 setup 측정이 없다는 뜻이다. 양 arm의 모든 48 cell에서 integration/output 구간의 allocation counter가 절대값으로 모두 0이었다. 이는 기존 Rust GlobalAlloc 관측 범위이며 peak/live/RSS bytes, 외부 malloc, model construction 또는 object teardown 계측으로 확대해 읽으면 안 된다.

## Named analytic error와 측정 범위

전체 14회 실행에서 requested times의 최대 절대오차는 0.00011925901273479589다. Route별 최댓값은 C2=8.7932995329609298e-08, C3=0.00011925901273479589다. 이는 명시한 Riccati 해를 f64로 평가한 reference와의 finite sample 차이이며, 전체 연속 구간의 rigorously enclosed ODE error가 아니다. 이 grid는 rtol=atol=1.0의 동일 옵션 비교이며 G0 정확도 qualification을 대신하지 않는다.

Fresh cell의 시간은 workspace/backend/output buffer setup + integration/output materialization이고 reused cell은 integration/output이다. immutable model construction은 별도로 기록했으며 JSON/reference 검사와 teardown은 이 solver phase clock 밖에 있다.

## Build source identity

두 build의 source manifest는 정확히 두 entry에서 다르다. 따라서 whole-tree byte identity가 같다고 말하지 않는다.

| 경로 | Baseline SHA-256 | Candidate SHA-256 |
|---|---|---|
| crates/vigilode-bench/Cargo.lock | a950b787aa8a0d6c5d3432edc3afcbf53d366c71f797888094693eda476f734e | d39e7574f2312fa8688dba46a984ce859eed10906f82160f92fe713e16186f18 |
| crates/vigilode/src/evo_wave06.rs | efb09b1cb424240bf86950968ccc7a64e49133de2867fdff149349a553d735ac | 1f9b0e0b3bd552791f6ab7acb257df7c579421d85b48105dceac839e860ba243 |

vigilode-bench는 자체 [workspace]를 선언한 별도 crate이며 root workspace member 목록과 vigilode dependency에 포함되지 않는다. 그 별도 Cargo.lock 변화는 root에서 -p vigilode --example probe를 빌드한 dependency closure 밖이다. root probe closure 안에서 관측된 source 변화는 evo_wave06.rs의 cache 구현이다. 이 구분과 두 manifest의 실제 차이를 함께 보존한다.

## 결론

구현은 이 finite grid의 stored outputs·work·stats를 보존했고 integration allocation을 추가하지 않았다. setup에는 24n bytes와 zeroed allocation 1회가 추가되며 비용 결과는 mixed다. 이 결과를 solver qualification, production default 승격, 원래 G0 달성 또는 일반적 속도 우월성으로 바꾸지 않는다. 모든 불리한 cell과 원 raw 자료를 유지한다.
