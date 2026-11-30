# N03-R1: finite bound after outward adjustment

Independent C9 review identified a material arithmetic contract failure: N03 trusted successful scalar add_up/mul_up/div_up results to remain finite. The core directed add can round MAX + 1 to finite MAX, detect positive TwoSum error, then return Ok(MAX.next_up()) = Ok(infinity).

## Exact discriminating fixture

n = 1, s = 2, D = 1/2, h = 1/2, gamma = 1, y0 = 0, f(y) = 1, L = 0, alpha = 0, strict-lower Gamma = 0, khat = (0,0). Both actual residual magnitudes are 1/2 and both inverse gains are 2, so the exact composed radii are (1,1). Main row (f64::MAX,1) contains only finite binary64 numbers. Its final nonnegative readout sum cannot have a finite binary64 upper enclosure.

The added fourteenth test asserts the radii equal (1,1), then requires main() to return ArithmeticOverflow. In attempt02_red it actually reached the readout and returned Ok with bound = infinity; the focused test failed with exit 101. This is an observed producer → composer → consumer failure, not only a primitive-level conjecture or a failure in earlier interval padding.

## Minimal correction

A private finite_nonnegative helper checks a scalar result after the directed operation returns. It rejects nonfinite or negative values. N03 applies it to:
- existing inverse gain and scalar reciprocal gain;
- residual norm division;
- composed upper add/multiply;
- output bound add/multiply.

Interval operations retain their existing checked Interval construction. The original GainEvidence is unchanged. No core arithmetic, N02 evidence, acceptance threshold, model semantics or fixture values were changed.

The reviewer read the source delta and accepted this correction. The authoritative final 14-test run passed, including this discriminator, with unchanged code/input hashes. The final result is not inferred from the previous 13-test run.

## Preserved evidence

- attempt01: initial 13-test historical pass and 14-test N02 regression.
- attempt02_red: observed failed discriminator, execution/argv/limits/source hashes, logs and production before-source snapshot.
- attempt03_final: repaired 14-test pass and explicit N02 regression reuse identity.
- run_review_repair.py: bounded reproduction runner; use red on the preserved pre-repair source in a separately authorized isolated tree, or final on the recorded repaired source. It intentionally refuses to overwrite existing execution directories.

The failed source snapshot is evidence, not a second installed implementation. No repeat audit of the ancestry of core directed arithmetic is claimed or needed for this N03 repair.
