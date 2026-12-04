# ③ 실제 API 비용·저장·계산량 해석

근거 상태: 원 캠페인은 implementation-verified / numerically checked, 본 수치 해석은 derived이다. 추가 solver 실행·빌드·tolerance 조정 없이 기존 결과만 읽었다. 원 입력은 `../campaign_001/RESULTS.json`, `RUNS.jsonl`, `../CONTRACT.json`이며 SHA와 exact 수치는 SUMMARY.json에 있다.

## 1. 핵심 결론

750/750 native record가 유효하다. 구성은 primary plain612, route plain42, callback48, allocation48이다. 17/17 pair가 적어도 하나의 사전 지정 target에서 strict same-error admission된다. 모든 target이나 임의 문제에 대한 인증을 뜻하지 않는다. 같은 ARK43의 output policy쌍은 출력 bits와 native work가 같다. q12 fresh의 네 case는 모두 CI>1이나 reuse H01/H08은 CI가1을 포함한다. K1/reset ratio는 K1/reset 방향1.145612이므로 reset이 빠르다.

## 2. 통계·시간 경계

3warmup 뒤15paired blocks. R=exp(median(log(T_first/T_second))), CI는 원 percentile bootstrap10000회(seed20261203) 결과다. fresh T=caller setup+integration API+requested output/history discard; reuse T=같은 mutable 객체 prime 뒤 두 번째 API+output. model·metadata·validation·JSON·process startup/stdout은 제외한다. 각 arm/phase 중앙값은 개별 중앙값이므로 합과 비가 paired 통계와 같을 필요가 없다. IMEX-1 q12fresh의 arm 중앙시간 비는 약1.806이나 paired R은1.213이다. pairing을 버려 큰 speedup으로 주장하지 않는다. shared host이며 SMT sibling은 예약하지 않았다.

## q12 full / sampled

| case | life | full ms | selected ms | R | 95%CI |
|---|---|---|---|---|---|
| H01 | fresh | 0.397196 | 0.35624 | 1.04910814 | 1.04220419–1.11008485 |
| H01 | reuse | 0.310473 | 0.311245 | 1.02402124 | 0.990268545–1.10487558 |
| H04 | fresh | 14.531992 | 12.372822 | 1.17398048 | 1.16142585–1.18582535 |
| H04 | reuse | 14.546531 | 12.358416 | 1.17026814 | 1.16281205–1.18376518 |
| H08 | fresh | 28.044789 | 27.509583 | 1.01493291 | 1.01206643–1.01641297 |
| H08 | reuse | 25.144055 | 25.120631 | 1.0025511 | 0.999892718–1.00445336 |
| IMEX-1 | fresh | 28.638538 | 15.861112 | 1.21320143 | 1.14982946–1.83524222 |
| IMEX-1 | reuse | 28.99049 | 23.374971 | 1.24493062 | 1.23683496–1.28145979 |

## q2 full / endpoints

| case | life | full ms | selected ms | R | 95%CI |
|---|---|---|---|---|---|
| H01 | fresh | 0.321273 | 0.285977 | 1.06418185 | 0.886913596–1.12342251 |
| H01 | reuse | 0.336754 | 0.315743 | 1.06314573 | 0.899242671–1.06870144 |
| H04 | fresh | 14.873845 | 12.736808 | 1.17101082 | 1.1595105–1.17965898 |
| H04 | reuse | 14.642701 | 12.092125 | 1.20301117 | 1.14855991–1.22539421 |
| H08 | fresh | 27.384306 | 26.947505 | 1.01364216 | 1.01178939–1.01972884 |
| H08 | reuse | 24.412438 | 24.310898 | 1.00338702 | 0.9958821–1.01612776 |
| IMEX-1 | fresh | 28.647763 | 23.221792 | 1.22683914 | 1.21740134–1.23967604 |
| IMEX-1 | reuse | 29.404827 | 22.704389 | 1.31483589 | 1.28565781–1.53680758 |

q2는 endpoint-only 오차 계약이며 q12와 합쳐 판단하지 않는다. H01 q2 sampled의 coefficient builds=0이어도 scratch768B와 row metadata48B는 남는다. endpoint만 필요하면 명시 Endpoints가 적절하다. full은 history를 보존하는 API를 실제 호출하되 이 consumer는 요청값을 조회한 뒤 post_output에서 버린다. 사후 임의시점 query를 필요로 하는 소비자는 retained API의 수명을 그대로 유지해야 한다.

## 3. 오차 gate와 nominal tolerance

E=max_t ||y−y_ref||₂/max(||y_ref||₂,10⁻³⁰), d=frozen reference proxy. 조건은 max(E+d)≤τ, d≤τ/100, min(E−d)>0, max(E+d)/min(E−d)≤1.25다. d는 경험적 reference 분해능이며 엄밀한 연속시간 오차 상계는 아니다.

| case | rtol | q2 E | q12 E | q2 허용τ | q12 허용τ |
|---|---|---|---|---|---|
| H01 | 1e-8 | 2.29326495e-09 | 5.83731196e-08 | 0.0001,1e-06,1e-08 | 0.0001,1e-06 |
| H04 | 1e-8 | 3.06108488e-07 | 3.67074515e-07 | 0.0001,1e-06 | 0.0001,1e-06 |
| H08 | 1e-8 | 1.3288251e-08 | 3.3746934e-08 | 0.0001,1e-06 | 0.0001,1e-06 |
| IMEX-1 | 1e-8 | 3.09104152e-09 | 1.27863132e-08 | 0.0001,1e-06,1e-08 | 0.0001,1e-06 |

네 case 모두 q12 E>1e-8이므로 q12에서 τ=1e-8은 통과하지 않는다. 허용 target은1e-4와1e-6이다. H04 K1/reset은 rtol1e-6에 E=4.786693816326e-5 /4.785354587234e-5, τ=1e-4에서만 admission된다. nominal tolerance를 global error로 읽지 않는다.

## 4. q12 plain phase 중앙값(ms)

아래 setup은 reuse에서도 보존하지만 measured second-call 합계에서 제외한다. 각 phase 중앙값 합은 total 중앙값과 다를 수 있다.

| case | life | arm | setup | API | post | model | validation |
|---|---|---|---|---|---|---|---|
| H01 | fresh | ark43-full | 0.017093 | 0.373281 | 0.006241 | 0.047459 | 0.001723 |
| H01 | fresh | ark43-sampled | 0.015369 | 0.33505 | 0.004148 | 0.049132 | 0.001613 |
| H01 | reuse | ark43-full | 0.012984 | 0.30874 | 0.001733 | 0.045996 | 0.001293 |
| H01 | reuse | ark43-sampled | 0.015188 | 0.311195 | 4e-05 | 0.046307 | 0.001253 |
| H04 | fresh | ark43-full | 0.024697 | 14.327247 | 0.184998 | 0.075843 | 0.002725 |
| H04 | fresh | ark43-sampled | 0.02664 | 12.336063 | 0.005771 | 0.082205 | 0.004999 |
| H04 | reuse | ark43-full | 0.026449 | 14.3975 | 0.148078 | 0.075181 | 0.002284 |
| H04 | reuse | ark43-sampled | 0.024667 | 12.358366 | 8e-05 | 0.075272 | 0.002174 |
| H08 | fresh | ark43-full | 1.221246 | 26.78998 | 0.035016 | 0.994831 | 0.014898 |
| H08 | fresh | ark43-sampled | 1.199776 | 26.296532 | 0.007424 | 0.995872 | 0.015248 |
| H08 | reuse | ark43-full | 1.18066 | 25.11488 | 0.023434 | 0.942141 | 0.014968 |
| H08 | reuse | ark43-sampled | 1.181151 | 25.120571 | 0.00012 | 0.938294 | 0.015479 |
| IMEX-1 | fresh | ark43-full | 0.471036 | 26.988525 | 1.145273 | 8.900164 | 0.102813 |
| IMEX-1 | fresh | ark43-sampled | 0.383752 | 15.485957 | 0.002865 | 5.825684 | 0.054232 |
| IMEX-1 | reuse | ark43-full | 0.520649 | 28.349044 | 0.601631 | 8.868495 | 0.103464 |
| IMEX-1 | reuse | ark43-sampled | 0.519618 | 23.374801 | 0.00011 | 8.431192 | 0.094638 |

fresh/reuse는 수행 시점과 host 상태도 다른 별도 stratum이다. 그 중앙값을 나누어 cache speedup을 주장하지 않는다. 동일 backend를 유지해도 native factorization 수는 그대로 남을 수 있다.

## 5. callback audit 구성비(%)

단일 fresh q12 sampled audit에서 component/API를 계산했다. 별도 audit 절대시간을 서로 빼서 paired speedup 원인 기여율로 삼지 않는다.

| case | arm | F | L | prepare | solve | residual |
|---|---|---|---|---|---|---|
| H01 | ark43-sampled | 24.4851869 | 1.25873723 | 15.4479247 | 18.2773357 | 40.5308155 |
| H04 | ark43-sampled | 7.95991165 | 1.69719975 | 21.5855946 | 18.8289446 | 49.9283494 |
| H08 | ark43-sampled | 1.55581216 | 0.349590861 | 70.7998616 | 21.1369987 | 6.15773676 |
| IMEX-1 | ark43-sampled | 1.29621015 | 3.03101288 | 0.0137021995 | 20.6488765 | 75.0101982 |
| H04 | k1-sampled | 3.01839105 | 0.626408017 | 12.7687316 | 64.8640274 | 18.7224419 |
| H04 | reset-sampled | 3.30939654 | 0.727831033 | 0.126323777 | 74.1585668 | 21.6778818 |

H08 sampled prepare70.80%+solve21.14%는 선형 backend가 주된 비용임을 보여준다. output 최적화의 fresh 약1.49% 이득과 reuse CI가1을 포함하는 결과에 부합한다. IMEX-1 residual75.01%에는 내부초기화·stage/vector·controller/norm·observer/storage·계측이 모두 포함되어 observer75%라고 분해할 수 없다.

## 6. H04 K1/reset: iteration 감소와 시간 증가

K1/reset=1.14561225 [ 1.14360051, 1.14836375 ]. K1은 reset보다14.5612% 긴 시간, reset은 K1보다12.7104% 작은 시간이다. K1/reset plain 중앙시간은9.474215/8.252106ms다.

| work | K1 | reset |
|---|---|---|
| accepted_steps | 251 | 251 |
| rhs_calls | 1506 | 1506 |
| linear_solves | 1255 | 1255 |
| linear_iterations | 2327 | 2999 |
| linear_matvecs | 5069 | 5509 |
| jvp_calls | 5133 | 5509 |
| orthogonalization_inner_products | 27730 | 18010 |
| orthogonalization_vector_updates | 44085 | 24285 |
| recycle_projection_calls | 1236 | 1004 |
| recycle_cross_operator_refreshes | 232 | 0 |
| recycle_refresh_matvecs | 64 | 0 |
| recycle_updates | 1951 | 1255 |

| arm | prepare ms | solve ms | residual ms |
|---|---|---|---|
| k1-sampled | 0.810959 | 4.1196 | 1.189087 |
| reset-sampled | 0.006792 | 3.987254 | 1.165546 |

K1 iterations는2999→2327이나 inner products18010→27730, vector updates24285→44085로 늘어난다. prepare0.810959ms 대0.006792ms 및 K1의 cross-operator refresh232회는 recycling/refresh/orthogonalization 비용이 이익을 상쇄하는 구체적 설명 후보다. orthogonalization 독립 timer가 없어 인과 기여율은 미분리다. reset도 projection1004회 등 within-step reuse가 있으므로 무재활용 방식이라고 부르지 않는다.

## 7. capacity / cumulative allocation volume / RSS

full은 history payload capacity이고 별도 requested output도 생성한다. sample은 observation+coefficient scratch+row metadata이며 일반 backend/workspace·step기록·allocator bookkeeping은 제외한다.

| case | n | S | full history B | sample output B | sample scratch B | sample metadata B | sample 합 B |
|---|---|---|---|---|---|---|---|
| H01 | 32 | 29 | 33552 | 3168 | 768 | 288 | 4224 |
| H04 | 64 | 836 | 2138624 | 6240 | 1536 | 288 | 8064 |
| H08 | 1008 | 15 | 524296 | 96864 | 24192 | 288 | 121344 |
| IMEX-1 | 8192 | 22 | 8519952 | 786528 | 196608 | 288 | 983424 |

sampled는 모두 retained_segments=0, coefficient_builds=10이다. full의 S=29/836/15/22이다. 이 값은 process peak/RSS가 아니다.

다음 누적 요청량: calls=alloc+alloc_zeroed+realloc, bytes=allocated_requested_bytes+reallocated_new_bytes. realloc old bytes를 빼지 않는다. fresh는setup+API+output, reuse는API+output만 청구한다.

| case | life | full calls | sample calls | full bytes | sample bytes |
|---|---|---|---|---|---|
| H01 | fresh | 100 | 94 | 75911 | 26447 |
| H01 | reuse | 33 | 27 | 54495 | 5031 |
| H04 | fresh | 129 | 98 | 4293527 | 51327 |
| H04 | reuse | 58 | 27 | 4251583 | 9383 |
| H08 | fresh | 5842 | 5841 | 15043245 | 14543237 |
| H08 | reuse | 4903 | 4902 | 7632125 | 7132117 |
| IMEX-1 | fresh | 113 | 107 | 15552471 | 2969247 |
| IMEX-1 | reuse | 33 | 27 | 13698015 | 1114791 |

H04sample reuse9383B에 비해 H08sample reuse는7132117B/4902요청이 남는다. output history 제거가 allocation-free solver를 뜻하지 않는다. foreign malloc·peak live memory·RSS는 측정되지 않았다(null). 8GiB 주소공간 제한은 측정된 RSS가 아니다.

## 8. 실제 DOPRI / RODAS route 진단

다음 H01 q12는 각3회 plain 진단이다. cross-method speed winner 또는 충분한 latency 통계로 해석하지 않는다.

| arm | median ms | E | accepted | RHS | solves | factor | JVP |
|---|---|---|---|---|---|---|---|
| dopri-clipped | 0.067597 | 1.07031447e-09 | 18 | 109 | 0 | 0 | 0 |
| dopri-sampled | 0.073789 | 1.11599089e-08 | 15 | 91 | 0 | 0 | 0 |
| rodas-sequential-full | 0.891846 | 1.71605422e-09 | 20 | 160 | 160 | 20 | 0 |
| rodas-sequential-sampled | 0.860599 | 1.71605422e-09 | 20 | 160 | 160 | 20 | 0 |
| rodas-fast-full | 0.270318 | 1.71605364e-09 | 20 | 160 | 160 | 20 | 0 |
| rodas-prepared-full | 0.293573 | 1.71605376e-09 | 20 | 160 | 160 | 20 | 20 |

DOPRI clipped는 solve_observed/StepLandings에서 18 accepted/RHS109/E≈1.07e-9, sampled는 solve_dense_observed/quartic에서 15 accepted/RHS91/E≈1.116e-8이다. q2는 두 경로 모두 15 accepted/RHS91이며 endpoint 오차가 같지만, q12에서는 output 시점이 clipped mesh를 바꾼다. 같은 연산·같은 오차의 storage 최적화 쌍이 아니다.

RODAS sequential full/sample은 sequential-dense-v2(with_segments/with_partial)로 requested 값과 work가 같다. H01 fast facade는 fast-banded-dense-v1, PreparedSparse는 fast-client-dense-v1을 실제 선택했다. 모두 20 accepted/RHS160/solves160/factor20이지만 prepared는 JVP20을 추가하며 float 결과도 서로 완전히 같지는 않다. assembly/backend 경로가 달라 work 숫자만으로 wall 비용을 예측할 수 없다. exact API receipt/run_id는 SUMMARY.json에 있다.

## 9. 정책과 남은 미분리 항목

endpoint 요구에는 Endpoints, 알려진 요청 시점에는 RequestedSamples, 사후 임의시점 query에는 RetainedContinuous가 타당하다. 이것은 caller-selected family 안의 계약 선택이고 case ID/reference로 solver를 바꾸는 규칙이 아니다. 생산 기본값·release G0·전체 solver 승자는 변경하지 않는다. H08 factorization 상세, IMEX-1 residual 세분, Krylov orthogonalization 독립 시간, foreign allocation/RSS는 미분리 상태이며 0으로 대체하지 않았다.

재현: build_interpretation.py는 원 결과만 읽고 원 CI를 복사한다. 수식은 ../profile_campaign.py의 strict_gate/bootstrap_logs/summarize_pairs에 있다. phase/allocator는 crates/vigilode/examples/rdi_profile/{consumer,instrumentation}.rs이며, source/binary binding은 ../profiling/FINAL_MANIFEST.json에 있다.

## 10. 모델 생성·직렬화·호출 전체 수명

다음은 q12 sampled의 기존 plain15회 중앙값(ms)이다. 별도 phase 중앙값들은 합산되지 않는다. model은 frozen factory의 구성 비용이고, serialization은 JSON Value를 문자열로 만드는 한 번의 pass다. metadata Value 생성·receipt append·stdout I/O는 serialization 시간에 포함되지 않는다.

| case | life | model | setup | API | post | validation | JSON | Tsolver | outer |
|---|---|---|---|---|---|---|---|---|---|
| H08 | fresh | 0.995872 | 1.199776 | 26.296532 | 0.007424 | 0.015248 | 0.448303 | 27.509583 | 38.830298 |
| H08 | reuse | 0.938294 | 1.181151 | 25.120571 | 0.00012 | 0.015479 | 0.863273 | 25.120631 | 65.877603 |
| IMEX-1 | fresh | 5.825684 | 0.383752 | 15.485957 | 0.002865 | 0.054232 | 3.698404 | 15.861112 | 38.403588 |
| IMEX-1 | reuse | 8.431192 | 0.519618 | 23.374801 | 0.00011 | 0.094638 | 6.262666 | 23.374971 | 90.711152 |

IMEX-1 fresh의 model5.826ms와 JSON3.698ms는 Tsolver15.861ms에 비해 작지 않다. 따라서 kernel 중심의 solver-call 성능과 전체 workflow 지연을 함께 구분해야 한다. reuse는 prime 상태와 measured 상태를 모두 JSON에 보존하므로 직렬화량 자체가 fresh보다 크다. outer process는 prime integration·model/setup·metadata·검증·I/O·프로세스 수명까지 포함하며, 그 차이를 모두 solver overhead 또는 cache overhead로 해석할 수 없다. 실제 전체 호출 지연은 raw outer_process_seconds에 보존돼 있지만 paired speed ratio의 T는 명시한 solver-call 경계다.

