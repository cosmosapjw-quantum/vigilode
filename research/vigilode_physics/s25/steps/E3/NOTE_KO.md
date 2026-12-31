# E3 노트 · 전체 수명주기 비용 비교와 나눗셈 제거 ABAB 최적화

- 초기화·전처리·적분·관측량 추출·종료 처리를 모두 포함한 전체 수명주기 비용을 `AnisotropicPeriodicHeat`(8차), `CartesianLaplacian4Sbp` + `MolLineStagePreconditioner` RODAS5P, `CartesianLaplacian`(r=1) RODAS5P 3경로에서 비교했다.
- 오차 목표(`1e-4, 1e-7, 1e-9`)에 도달하지 못한 사례는 `TARGET_NOT_REACHED`로 별도 기록하며 가속비 산정에 절대 포함하지 않는다.
- S24 `periodic::advance`의 내부 루프 나눗셈/나머지 연산(`(j/stride)%n`, `(i+k)%n`)을 제거한 3중 루프 `advance_fast`는 동일한 좌→우 가산 순서를 유지해 2D `64²`, 3D `32³`, `48³` 전 셀에서 **IEEE-754 `to_bits()` 비트-동등성**을 통과했으며, 교대 5쌍 **ABAB** 벤치마크로 가속비를 측정했다.
