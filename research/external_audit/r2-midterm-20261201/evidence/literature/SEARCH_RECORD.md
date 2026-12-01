# 문헌 확인 기록 (검색 요약 수준, 본문 미정독)

날짜 2026-12-02. 일반 웹 검색(표준 모드) 4회. 검색어에는 프로젝트 이름이나 개인정보를 넣지 않았다. 결과의 요약 문장만 읽었고 본문은 열지 않았다. 그래서 여기 적은 내용은 `literature-supported(검색 요약)`로만 쓰고, 감사의 판정은 아래 문장에 기대지 않는다(배경 설명에만 쓴다).

| 검색 | 쓴 문장 | 근거로 남긴 링크 |
|---|---|---|
| KLU sparse direct solver circuit simulation matrices compared with supernodal LU for PDE grid matrices performance | KLU는 회로 행렬용이며 극단적으로 희소해 supernode를 쓰지 않는다는 설계 설명이 있고, supernodal 블록 구조는 격자 PDE 행렬의 전형이라는 서술이 있다. KLU와 supernodal의 격자 시간 비교 수치는 나오지 않았다. 따라서 이 감사의 CVODE+KLU 비교를 외부 우위의 근거로 쓰지 않는다 | [Sparse Matrix Methods for Circuit Simulation Problems](https://link.springer.com/doi/10.1007/978-3-642-22453-9_1), [State-of-The-Art Sparse Direct Solvers](https://arxiv.org/pdf/1907.05309), [ShyLU node](https://arxiv.org/pdf/2506.05793) |
| Rosenbrock methods require exact Jacobian order reduction inexact Jacobian W-methods Steihaug Wolfbrandt | Rosenbrock-Wanner 방법은 DAE에서 Jacobian이 부정확하면 차수를 잃을 수 있고, W-방법은 임의 행렬을 허용한다는 서술이 있다(선언이 틀린 pattern의 조용한 오차(D3)를 이해하는 배경). 1979년 원논문 본문은 확인하지 않았다 | [Rosenbrock-Wanner Methods: Construction and Mission](https://ar5iv.labs.arxiv.org/html/2002.12028), [BIT (BF01952786)](https://doi.org/10.1007/BF01952786) |
| work-precision diagram benchmarking ODE solvers compare at equal achieved error not equal tolerance | 벤치마크 문서들은 오차와 시간을 함께 보고, 기준해에 대한 오차를 측정한다. 같은 달성 오차에서 보간 비교한다는 문장은 찾지 못했다(이 감사의 작업-정밀도 절차는 스스로 정한 것) | [SciML Benchmark Suite](https://docs.sciml.ai/DiffEqDevDocs/dev/alg_dev/benchmarks/), [Filament Work-Precision](https://docs.sciml.ai/SciMLBenchmarksOutput/dev/ComplicatedPDE/Filament/), [arXiv 1807.06430](https://arxiv.org/pdf/1807.06430) |
| BDF CVODE versus Rosenbrock method stiff ODE Jacobian factorization cost per step number of factorizations comparison | BDF는 스텝당 암시적 풀이가 하나이고 Rosenbrock은 한 번의 인수분해를 여러 stage가 공유한다는 질적 설명이 있다. 정량 비교 연구는 나오지 않았다 | [CVODE mathematics (SUNDIALS)](https://sundials.readthedocs.io/en/latest/cvode/Mathematics_link.html), [Differences Between Methods for Solving Stiff ODEs](https://stochasticlifestyle.com/differences-between-methods-for-solving-stiff-odes) |

이전 세션에서 본 검색 요약(arXiv 2611.23027, 2407.01785, Buckeridge·Scheichl)의 원문은 이 기록에 없고 이 감사의 어떤 판정에도 쓰지 않았다.
