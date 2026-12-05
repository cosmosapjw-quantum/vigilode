# Exact continuous certificate on actual native C2 packets

2026-12-06 Asia/Seoul. Mathbox execution completed with exit0 and a valid v2 manifest. The source/result hashes, software versions and limits are in continuous_exact_run/manifest.json. The script independently formed D=p'_theta/h-f(p) from the captured polynomial and rational model, matching the independently exported defect coefficients exactly. No native rerun, changed step size, tolerance tuning, or external reference solution was used.

The exact model boxes are K=[-1,1]^d. The comparison matrices are M=-1 in the scalar case and M=[[-1,12,0],[0,-3,2],[0,0,-5]] in3D. With the nonnegative strictly upper-triangular B>=M and exact Bernstein residual bounds delta, rho=h theta delta+(h theta)^2 B delta/2+(h theta)^3 B^2 delta/6 (terms vanish in lower dimensions). The exact finite identities, nonnegative Bernstein coefficients of both barrier signs, zero initial radius and strict tube inclusion all hold.

| Quantity | Scalar quadratic | Triangular3D |
|---|---:|---:|
| h | 1/32 | 1/128 |
| p degree | 5 | 5 |
| D component degrees | 10 | 10,5,5 |
| Exact-bound delta, decimal display | 6.1465222792936835e-9 | 5.956255833297527e-10,7.874127217171012e-10,1.027001738496343e-9 |
| rho endpoint, decimal display | 1.920788212279276e-10 | 4.943642871144956e-12,6.214345099992999e-12,8.02345108200268e-12 |
| Whole-slab frozen normalized bound, decimal display | 7.387646970304909e-4 | 7.001649772595737e-5 |
| Minimum certified box margin, decimal display | 0.75 | 0.7420891150518828 |

The authoritative constants are exact rational strings in evidence.json. The displayed floating-point decimals are approximations to those constants. Safe rounded-up presentation bounds are 1.921e-10 and (4.944e-12,6.215e-12,8.024e-12); the corresponding frozen-normalized bounds are less than7.388e-4 and7.002e-5.

The normalized continuous bound uses fixed scales s_i=atol+rtol max(|native y0_i|,|native y1_i|) and sqrt(mean((rho_i(1)/s_i)^2)). Every rho_i has nonnegative power coefficients, so this endpoint radius bounds rho at every normalized time. This is a norm bound for the true ODE versus the represented polynomial, not a reinterpretation of the native embedded estimator. The native accepted embedded norms were about1.243e-4 and1.226e-5.

For each of the17 captured times in each case, the exact rational polynomial-to-returned-binary64 discrepancy is added to rho(theta). Thus the recorded returned values also have model-bound true-error enclosures at those times. The separate native source-grouped formula matched all68 component samples bit-for-bit. An all-time floating-point evaluation certificate is not claimed.

Additional checks compare two independent subdivision constructions (power substitution and de Casteljau), preserve physical derivative scaling h_child=h*(b-a), and verify inherited hull nesting. Twenty-seven exact numerator/denominator controls lie within the WRMS bounds. Predeclared acceptance, rejection and undecided examples discriminate the interval rule; a denominator-only perturbation flips the exact normalized decision. The small min-plus graph has3 compatible paths and optimum4; naive local choices produce an incompatible cost2 pair. A quantitative composition triple agrees under both parenthesizations.

These checks validate the stated finite computation and its native input binding. Universal validity comes from the reviewed mathematical proofs, conditional on their explicit assumptions. Native two-case success does not certify a generic fifth-order method, controller-trace preservation, same-error speedup, or the unchanged production G0 gates.
