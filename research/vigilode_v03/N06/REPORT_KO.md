# V03-N06 연구 결과

판정: completed / qualified_limited. 고정 actual shift에서 typed P/U mass-pencil connection, original residual, physical output의 exact represented enclosure 구현. N02 core identity/metric 재사용; live N02/N03 generic stage 연결은 미수행.

첨부 3->2 예제 det M=0, det D=z(5 z^2+12 z+6). z=1/2에서 det D=53/8, det Dbar=25/4, E_D=[[-1,7/2,-3],[-1/2,-5/2,3/2]], exact rational readout=-3492404/3978975. SymPy 65 assertions (6 rational/represented cases), Wolfram exact 일치. P와 U를 모든 항에서 일관되게 바꾸면 identity는 대수적으로 상쇄 가능하므로 typed port가 중요하다.

실제 binary64 입력의 weighted infinity state/equation metrics는 서로 다르다. Neumann proof q<1로 inverse gain을 직접 검증했다. Signed transport는 Rbar F+(I-Rbar Dbar)delta의 두 번째 항을 q*kappa*||F||로 감싸고 readout mismatch를 더한다. z=1/2 direct gap [-0.8777144867710905,-0.8777144867710903], norm-only bound 21.325465477918332, signed gap [-0.8777144867710992,-0.877714486771081]. z=1/4 norm 21.941373366876732 signed abs upper 3.227457702625494; z=1/8 norm 23.03131047242632 signed abs upper 8.227903246945102. Direct bound는 이미 두 벡터가 있으면 싸고 더 좁다; decomposition은 서로 다른 표현의 defect 소유권과 조합을 위해 유지한다.

실제 InvariantModulePlan::evaluate의 2->1 후보 x=(0.5,0), y=.5, B=[[-2,1],[0,-3]], V=(1,0)^T,W=(1,0), H=-2, b=(1,1), z=.5. WV=I, BV=VH, WB-HW=(0,1); off-image RHS=(0,1), full rho=(0,1), projected rho=0, computed readout gap=0, true source readout error=1/10. 기존 full-space 검증이 후보를 실제로 거절했다. Source goal correction upper .6000000000000003. LHS-RHS sign explicit adapter, missing full input, stale iterate/epoch, output mismatch, actual singular shift, represented versus non-dyadic target 검증. Coupled raw-U path는 source inspection only.

최종 Rust/Cargo 1.94.1: N06 5/5 + invariant_module_contracts 15/15, exact 65/65. 입력 hashes unchanged. 초기 norm-only 결과와 signed refinement 결과 보존. Native subagent unavailable; direct review and independent CAS, no independent model review/red-before-green. Fixed positive connections 4, dimensions 3->2,2->1 plus scalar binding. Dense inverse setup 비용이 있고 logical work counters만 기록; allocation/speedup 미측정. 실제 solver 경로와 기존 RC2/main/G0 변경 없음. N07 finite-family all-shift observation closure로 진행.
