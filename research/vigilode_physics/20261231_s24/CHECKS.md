# S24 verification receipt

Implementation 1345d60e800def140f6ec0bb0e16f6f61c3e1ee8. S23 cross-build f975651b9b45812fbb307dd53b71290ed64a58c6. The two source trees have matching native MOL, core, Krylov, lockfile and coefficient inputs. The entire trees are different. Both builds ran the new examples. All five native CSV files and nine binary impulse arrays compared byte for byte with cmp. The eight CSV files in the replay include three additional independent checks. CSV line endings are normalized for Git. The SHA-256 manifest covers the checked-in data.

The first test of the order ceiling failed because the test assumed a horizon of 64 would exhaust 64 degrees. The bound already passed at that horizon. The corrected test requires success at 64 and explicit refusal at 128. The supported horizon check now permits 128 for this negative control. Primary data cover 2, 8 and 16. No test thresholds were relaxed.

The plan recorded the initial three branches. The periodic moment-matched endpoint step was added after checking the spatial accuracy of the positive second-order semigroup. Its two variants were compared by the same native field tests, an independent moment linear system and Fourier multipliers. Both the Rust tests and the mathematical order argument matter. In particular a single observed refinement ratio is not evidence of an eighth-order method. Direct Wolfram evaluation of the moment and nonnegativity identities used the local kernel.

All quantities are development evidence. No official release, default activation, full workspace qualification, speed claim, general multigroup scattering or cosmological likelihood evaluation is implied.

## Extracted execution records

~~~text
prebuild exit 0
test result: ok. 13 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.01s
thfirst exit 101
assertion failed: choose(64., 0., 1., 0., 1e-13).is_err()
test result: FAILED. 2 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
thsecond exit 0
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
full3 exit 0
test result: ok. 15 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s
verify2 exit 0
test result: ok. 15 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s
x19final exit 0
test result: ok. 15 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s
same
offline exit 0
conservation equilibrium reciprocity azimuth 1.942890293094024e-16 9.658940314238862e-15 2.168404344971009e-19 2.0816681711721685e-17
free max, max gap40_80, max gap80_120 2.8699265186560297e-14 2.0328183580886616e-13 1.4477308241112041e-13
matched low_block.csv 120
matched periodic.csv 24
matched periodic8.csv 24
matched periodic_check.csv 32
matched polar.csv 9
matched positive.csv 21
matched pulse_check.csv 9
matched thomson.csv 120
replay exit 0
test result: ok. 15 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s
conservation equilibrium reciprocity azimuth 1.942890293094024e-16 9.658940314238862e-15 2.168404344971009e-19 2.0816681711721685e-17
free max, max gap40_80, max gap80_120 2.8699265186560297e-14 2.0328183580886616e-13 1.4477308241112041e-13
matched low_block.csv 120
matched periodic.csv 24
matched periodic8.csv 24
matched periodic_check.csv 32
matched polar.csv 9
matched positive.csv 21
matched pulse_check.csv 9
matched thomson.csv 120
symbolic exit 0
15.0.0 for Linux x86 (64-bit) (May 31, 2026)
{{(18 - 49*r$1454 + 84*r$1454^2 - 60*r$1454^3)/18, (r$1454*(6 - 13*r$1454 + 10*r$1454^2))/4, -1/20*(r$1454*(3 - 20*r$1454 + 20*r$1454^2)), (r$1454*(2 - 15*r$1454 + 30*r$1454^2))/180}, True, -12*r$1454*(-6 + 49*r$1454 - 140*r$1454^2 + 140*r$1454^3)}
~~~

An additional Python run with unrestricted BLAS threading changed the 80 vs 120 quadrature norm comparison by about 1.63e-15. The documented single-thread replay returned byte-identical metrics.json. Keep the environment settings in reproduce.sh for strict comparisons.
