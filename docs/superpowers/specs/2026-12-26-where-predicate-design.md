# Dynamic `where` Predicate Design

## Scope

Complete issues #158 and #159 on `release/v0.3.0`: statically validate pure,
terminating scalar and record predicates, lower predicate evaluation for
explicit membership tests, and carry successful membership evidence through
strict writes, calls, and returns.

The implementation must preserve the specification's separation between
static proof and runtime validation. An unproved strict write remains a
`MissingEvidence` error. Only an explicit runtime operation such as `x in T`
may establish a predicate witness for a dynamic candidate.

## Static validation

The declaration pass resolves predicates and all forward helper references
before validating them. It binds the contextual `value` name to the candidate
after the base domain is available and requires the result type to be `bool`.

The validation dependency graph contains predicate declarations, helper
functions, referenced types, constructors, typed writes, and membership
operations reached through those nodes. Reachability uses the language's
specified constant and flow facts; it does not use algebraic optimizer facts.
Every reachable draw, clock read, mutation, I/O operation, timer operation, or
restricted input rejects the predicate. Every reachable cycle rejects the
declaration and reports its dependency path. Finite loops are permitted after
their iterated domain and body dependencies pass the same checks.

Closed required validations continue to run during checking. Base scalar or
field constraints run before predicates. Predicate false produces
`ConstraintViolation`; predicate evaluation failure produces `PredicateError`.
Inherited refinements retain their source order.

## Predicate lowering

Each predicate stage is compiled once as an internal KIR function. The
function takes the stage's underlying candidate type as its sole parameter,
binds that register as `value`, and returns `bool`. Its expression is lowered
through the ordinary expression and call lowering paths, so short-circuiting,
field selection, nested helper calls, and checked operation failures have the
same behavior in the KIR interpreter and LLVM backend.

Validation lowering composes ordered stages:

1. inherited base validation;
2. the current refinement's primitive or text constraints;
3. record fields in ASCII field-name order, recursively;
4. the current predicate.

Each stage short-circuits only after the candidate observation has completed.
A false validation result skips later predicate stages. An executed operation
failure propagates instead of becoming false.

Internal predicate functions are emitted deterministically after source
functions and receive stable function IDs before call sites are lowered. They
are not exported and cannot be named from source.

## Flow evidence and atomicity

Flow facts gain validation witnesses identified by predicate-stage identity.
For `x in T`, the true branch records every stage proven for that unchanged
value and narrows its base and component facts. The false branch preserves the
original fact. Re-evaluation, reassignment, or a different expression has no
witness. Joins retain only witnesses present on every surviving path.

Strict destinations compare required predicate-stage identities with the
candidate's witnesses in addition to existing range, text, nominal, and field
facts. Consequently a guarded dynamic candidate is accepted, while an
unguarded or only partially validated candidate reports `MissingEvidence`.

Record construction and assignment validate all field destinations before the
record predicate can establish a successful value. Pending values and
candidate facts are staged until every required check succeeds. A false
predicate or evaluation error therefore leaves the previous stored value and
its restrictions unchanged.

## Verification

Tests cover scalar and record predicates, forward and nested pure helpers,
effect and dependency rejection, known constants, optimizer-resistant
`MissingEvidence`, field-before-record diagnostic ordering, guarded dynamic
membership, reversed and zero-length intervals, inherited predicate ordering,
runtime predicate errors, and failed-update atomicity.

The same executable fixtures run through KIR interpretation and native LLVM
builds at `-O0`, `-O1`, `-O2`, and `-O3` on every target exercised by the
repository matrix. Outputs, exit status, and error behavior must agree.
