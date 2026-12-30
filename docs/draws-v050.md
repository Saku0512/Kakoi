# Draws in the v0.5.0 development branch

A single draw `?T` selects one member of an eligible, nonempty finite domain. A counted draw such as `3?T` evaluates three independent draws with replacement and returns an array. `0?T` consumes no choices, but `T` must still be eligible.

Finite string, array and record draws select uniformly from the distinct values that satisfy all constraints. For example, an array with `unique: true` is sampled from the complete admissible arrays, not by drawing elements independently. Building and filtering a finite cover uses the compiler work budget; exhausting it reports `ResourceLimit` instead of silently changing the distribution.

Enum variants may have positive `@weight` values. Direct draws, including counted draws and random replacements, use weights normalized over the admitted variants. One aggregate draw is uniform over its complete values regardless of component enum weights. Weights do not change size, membership or enumeration.

A whole-type `=> random` policy preserves an already valid candidate without consuming a choice. An invalid candidate covered by the policy triggers one draw from the destination's admissible domain. Empty, infinite or unproved domains cannot use this policy. Directional random policies and lifetime attributes remain unsupported, so lifetime replacement accounting is not yet available.

For reproducible tests, `KAKOI_TEST_RANKS` supplies one zero-based rank per executed draw. Weighted direct enum draws use ranks over the sum of admitted weights; aggregate draws use ranks over their distinct admissible values. The interpreter and native executables consume choices in the same order. Seeded runs use the same choice stream in both execution modes. See the [compiler guide](compiler.md#single-draws) for the OS randomness and test-stream interfaces.
