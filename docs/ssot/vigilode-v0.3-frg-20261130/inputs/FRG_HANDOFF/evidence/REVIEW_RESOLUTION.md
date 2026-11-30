# 독립 검토와 반영 내역

한 차례의 fresh-context proof review를 수행했다. 원문 verdict는 **correct only after a stated restriction**이며, 내용과 당시 검토 대상의 identity는 `work/proof_review.md`에 그대로 남아 있다. 검토는 아래 수학적 의무에 관한 것으로, 기존 D8/D10 전체, 실제 Rust 실행, 수치 수렴 또는 novelty를 검증한 것이 아니다.

## 반영한 최소 수정

1. **Forward-step restriction.** 원래 `work/global_defects.md`의 norm bounds에는 `h`가 곱해지지만 `h >= 0`가 다시 명시되지 않았다. 검토자는 음의 step에서 해당 상계가 음수가 되는 구체적인 반례를 제시했다. 전달 범위를 `h > 0`인 forward attempt로 고정하고, 본문 §1 및 수정된 note §1에 명시했다. Backward stepping의 norm bound를 주장하려면 해당 scalar factor를 `|h|`로 고쳐야 한다. Signed algebraic identities 자체는 바꾸지 않았다.
2. **Scalar majorant definition.** `work/connections_and_reconstruction.md`의 (C9)는 RHS보다 작은 임의의 수를 허용하는 부등식 표기를 없애고, majorant를 그 RHS 또는 유효한 상계로 정의했다. 본문 식 (31)의 convention과 맞춘 표현 수정이다.
3. **Formal-precision scope.** 최종 algebra note와 본문은 DVR의 고정된 `B`-word module에 관한 결론을 선언한다. 임의의 제한된 shift-language가 같은 최소 module 또는 torsion을 가진다는 주장을 하지 않는다. 최종 algebra note의 finite alphabet 및 공통 output-space 전제는 검토자가 직접 읽었다.

검토자는 stage induction, local/global/continuous adjoint signs and remainders, localization/one-step invariance, all-shift polynomial closure 및 field converse, mass-pencil computed-vector signs, moving-metric first-exit, physical-event transversality를 확인했다. 위 restriction 외의 추가 material error는 발견하지 않았다고 보고했다. 이 확인은 proof assistant의 형식 인증과 다르다. 위 국소 수정 뒤 별도 검토 주기를 시작하지 않았다.

## 표기 대응

주 문서와 algebra note는 `E_D = U D - Dbar P`를 쓴다. Root exact fixture와 최초 Wolfram mass example은 `E_D_check = Dbar P - U D = -E_D`를 쓴다. 각 식의 부호가 이에 맞게 반대이므로 수학적 내용은 같다. 실행된 script를 표기 통일만을 이유로 변경하지 않았다.

## 수정 전 identity

| 파일 | 검토 당시 SHA-256 |
|---|---|
| `work/review_packet.md` | `03ac2d9a93e407a34baf02a8c4a85c1b811374b2c72c8e28494c3f7db0c7dbe4` |
| `work/global_defects.md` | `21742a71fe58ede6c27ef51e49c7b602b8e59b2b07f61310f3ce452d41fdf15f` |
| `work/connections_and_reconstruction.md` | `6b8e73dea885fe160941df55347db1be4831bebefebc1e96b24bed09600c8f2e` |
| 최종 `work/algebra_connection.md` | `1d0fe5d5cf8f517a1189332b8bc19f7d9cd3c6427ffc140232a8bc3c654367e3` |
| `work/proof_review.md` | `02da72dbf9ffb676a4da35f271eccb88ffcf6a5e7f3d8defc78f0101382acda3` |

`review_packet.md`와 검토 보고서는 수정하지 않았다. 아래는 최소 수정 뒤 note identity이며 전체 전달 파일의 byte identity는 최상위 `MANIFEST.sha256`에 있다.

- `work/global_defects.md`: `316968c3b9ed3947364d5fe614cf499dd1ff1c3a02c0ffe924e9507984735647`

- `work/connections_and_reconstruction.md`: `ad18dda383a8a25c3602877cee38219050c5df58534e6129249038fe89ad68fe`

- `work/algebra_connection.md`: `1d0fe5d5cf8f517a1189332b8bc19f7d9cd3c6427ffc140232a8bc3c654367e3`
