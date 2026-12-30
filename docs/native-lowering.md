# Native lowering boundary (v0.5.0)

`kakoi_core::check` still owns source acceptance, diagnostics, nominal types and
the canonical KIR. The interpreter executes that KIR directly. Native builds
pass the same verified KIR through `crates/llvm/src/lower_ir.rs` before LLVM
text is written. `kakoic FILE --emit kir` is unchanged;
`kakoic FILE --emit lowered` shows the new plan, including each register's
representation, operand conversion, value fact, effect and failure obligation.
`--emit llvm-ir` shows the verified LLVM output.

The lowering verifier checks the KIR again, recomputes facts, checks every
step's representation against its semantic type, validates native operation
signatures and all explicit `Direct`, `ReuseHandle` and `Box` uses. KIR's
verifier establishes local register dominance, block parameter and edge
types, reachable blocks, and function boundaries. The lower layer cannot
relax those checks. The LLVM `verify` pass still runs before and after
optimization and on the serialized artifact.

The representations are separate from Kakoi types: `Bool` is LLVM `i1`,
`UnicodeScalar` and ordered `EnumTag` are `i32`, `Binary64` is `double`, and
a proven signed or unsigned integer constant uses the narrowest of `i8`,
`i16`, `i32` and `i64`. Other integers use arbitrary
precision `BigInt`; rationals, aggregates, strings and dynamic enum values
stay in the Arena. Repeated enum constants share the same tag and tags sort
by the variant names used by KIR comparisons. Char constants are validated
Unicode scalars by the source parser; runtime char values are checked by the
Arena ABI. Dynamic Boolean, char and binary64 handles are unboxed once at
their definition. A handle is reused at mixed boundaries; an unboxed result
is boxed only when a KIR operation, transfer, call, return or output needs an
Arena handle. Aggregate updates and dynamic enum operations retain the
existing runtime implementation.

Native binary64 operations use LLVM's ordinary non-fast-math `fadd`, `fsub`,
`fmul`, `fdiv`, `fneg` and IEEE comparisons. `!=` is unordered, so NaN differs
from every value, including itself. Boxing normalizes NaN through
`Binary64::new`, while preserving signed zero and infinities. No native
integer arithmetic is introduced by this step: a native integer width is
selected only when the exact fact proves its signed or unsigned range.

Effects describe draw order, output and its possible failure, atomic array
updates, control-flow transitions, call-depth checks, return-frame handling,
traps and final cleanup. The verifier separately lists failure obligations
such as zero division, index errors, malformed pattern/character-set payloads,
choice stream exhaustion or invalid ranks, and resource limits. A typed KIR
value can still contain a malformed encoded string, so those runtime
operations remain marked as fallible even after type verification. Lowering
does not move, combine or omit effectful KIR instructions. A runtime operation
with no proven native implementation uses the established generic ABI.

`facts.rs` reconstructs facts from constants and real draw populations. It
preserves small finite sets including gaps, large signed bounds and known
nonzero values. Integer comparisons refine facts only along the matching
branch edge; joins union alternatives, and back edges widen parameters to
unknown so facts from earlier iterations cannot be reused. Function entry
parameters and call results start unknown. Unreachable and unknown are
distinct. Analysis does not inspect source-checker placeholder draw values,
failed paths or diagnostics. The only current narrowing decision uses a
verified singleton signed or unsigned width for a native integer constant. All other
integer operations retain arbitrary precision and runtime checks. The
analysis can lose precision without changing any program result.
