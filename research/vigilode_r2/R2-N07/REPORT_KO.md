# R2-N07: 외부 감사 반영, 실험적 preview 준비 및 종결

판정: **SCOPED_PREVIEW_TESTED_AWAIT_OWNER_APPROVAL**. R2의 7개 노드 종결.
Original Jacobian-free G0는 NOT_REQUALIFIED이며 정식 배포나 RC2 교체가 아니다.
N06의 0/70, 0/4 match, 실제 allocation counterexample 및 기존 공간수렴 실패는 역사적 사실 그대로 보존한다. Allocation을 독립적인 mandatory blocker로 사용하는 해석만 철회한다.

## 수행
- 외부 감사 3f274dca의 실제 결과를 근거로 N07에만 적용되는 추가 정책 문서를 확정했다. 사용자의 후속 연구 요청은 준비 및 연구 브랜치 게시 승인으로 해석했으며, 공식 릴리스 승인으로 해석하지 않았다.
- 별도 0.3.0-exp.1 소스 브랜치에서 workspace version과 lock의 local entries, API migration 및 sparse/JVP 계약, 예제와 회귀 시험을 수정했다. 기존 Rust 실행 코드 및 기본 routing을 변경하지 않았다.
- 공개 API에서 구조 누락 및 잘못된 JVP가 압축 복원 중 조용히 잘못된 값을 줄 수 있다는 문제를 문서에 명시했다. 런타임 검출 기능을 새로 구현한 것이 아니다. 정확한 전체 domain pattern 및 JVP는 계속 필수 전제다.
- 기존 RC2 vendor를 사용하고, 동일 source/overlay로 독립 archive 두 개를 빌드했다. 전체 bytes 동일. 필수 문서, manifest, vendor 변조/누락 negative probe 3개를 정상 거부하고 복구했다.
- 추출 패키지에서 별도의 fresh Cargo target, Rust 1.94.1, --frozen --release로 실제 검증했다. 실행 기록은 offline01/EXECUTION.json 및 해당 stdout/stderr에 있다.

## 실제 실행
- 31개 test binary: 31개 성공, 테스트 209 passed / 0 failed / 0 ignored. 기존 RC2 scoped 6개 및 FRG 12개 binary 포함. 두 실제 quickstart 성공. 실행 후 input immutable=True, verifier exit=0.

| grid | rtol | RC2 audit E | current banded E | sparse E | steps/rejected |
|---|---:|---:|---:|---:|---:|
| 64x128 | 1e-04 | 7.950482033126e-07 | 7.950482033126e-07 | 7.950482027408e-07 | 10/0 |
| 64x128 | 1e-06 | 3.208391447057e-08 | 3.208391447057e-08 | 3.208391432649e-08 | 15/0 |
| 96x192 | 1e-04 | 7.026527312112e-07 | 7.026527312112e-07 | 7.026527322155e-07 | 10/0 |
| 96x192 | 1e-06 | 2.818122120073e-08 | 2.818122120073e-08 | 2.818122163337e-08 | 15/0 |

독립 감사의 보관 CVODE/Radau 배열을 재사용했다. Reference disagreement는 64x128에서 1.6914e-12, 96x192에서 1.0181e-12이며 엄밀한 오차 상계는 아니다. 4개 회귀 조건에서 목표 오차 및 경험적 proxy를 고려한 ratio band를 충족했고, 현재 banded의 기록 오차는 RC2 감사 값과 일치했다. 감사의 measurement-profile CPU 6.9–13.2x와 instruction 7.7–14.0x 결과는 별도 증거이며 여기에서 다시 timed promotion을 시행하지 않았다.

## 남은 범위 및 결정
Allocation-only overhead의 고정 나머지 work 가정하 이상 가속비는 각각 200/189와 125/123이다. 이는 일반적인 성능 상한이 아니다. MathHarness의 역사 120 events 및 POLICY_STATE 보존, 신규 observation/Beta update 없음. 감사 기반 제안은 별도 보존했다. Singleton 탐색, 인위적 weight update 및 N08 생성은 하지 않았다.

이번 실행은 선택된 31개 binary에 대한 Linux x86-64의 release-profile 검증이며 full workspace/all features/all platforms 또는 RC2 전체 성능 회귀가 아니다. 독립 native subagent에 의한 새 검토는 수행하지 않았고, 이전 독립 감사 및 현재 직접 검토에 의존했다. 초기 원격 명령 전송 차단은 동일 요청 재시도로 복구되었다. 미해결 Jacobian-free G0, 공간차수, 전체 모델의 speed/accuracy 및 안정판 자격은 별개다. 새 sparse는 Jacobian을 조립하는 opt-in 경로다. 일반적인 3D 우위, continuum convergence, 타 solver 대비 우위, allocation-free, stable production을 주장하지 않는다.

소스 63012de3c23fa190d3e5c3c4b1797bac2c614ee0, tree d78febec8afbc114ed077e8b6c8d2fb718c9d055.
Archive: /home/cosmosapjw/vigilode-preserved/20261202-r2-n07-preview/vigilode-0.3.0-exp.1-preview-offline.tar.gz (23608628 bytes).
SHA-256: c58d82feac1370545491e64759c0e6600a98ec5e53c7f57a104ab3501afe2e3d
Manifest SHA-256: 7affd0eebb2ef8ed9e9f71ed9a97863fffb7add0a3f373a7d758c850bf3f51da

결정: N07 종결, next_node=null. 정확한 scope 및 archive에 대한 연구책임자의 명시적 승인 전에는 공식 릴리스/tag/main merge/crates.io 게시를 수행하지 않는다. RC2는 그대로 유지한다.
