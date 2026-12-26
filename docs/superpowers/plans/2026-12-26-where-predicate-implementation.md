# Dynamic `where` Predicate Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Complete static and dynamic scalar/record `where` predicate support for issues #158 and #159.

**Architecture:** Validate predicate dependency graphs before lowering, compile each predicate stage as a private KIR Boolean function, and attach stage witnesses to flow facts produced by explicit membership tests. Strict writes continue to require proof and never gain an implicit runtime fallback.

**Tech Stack:** Rust workspace, Kakoi KIR interpreter, LLVM backend, Cargo tests, Python backend-comparison harnesses.

**Spec:** `docs/superpowers/specs/2026-12-26-where-predicate-design.md`

## Global Constraints

- Base scalar and record-field constraints execute before cross-value predicates.
- Predicate false and predicate evaluation failure remain distinct outcomes.
- Static decisions use specification facts, never optimizer-only identities.
- An unproved strict write reports `MissingEvidence`; only explicit membership supplies dynamic evidence.
- Failed validation must not partially commit a binding or record.
- KIR and native `-O0` through `-O3` must agree.

## Review Focus

- A helper reachable only after an unknown branch must not be treated as safely unreachable.
- An inherited predicate followed by a narrower constraint must preserve source-stage order.
- A true membership witness must not survive reassignment, a different evaluation, or a one-sided join.
- A record with both a bad field and a false cross-field predicate must report the field failure.
- Division failure inside a nested predicate helper must propagate identically in KIR and native builds.

---

### Task 1: Complete predicate purity and termination validation

**Files:**
- Modify: `crates/core/src/check/predicates.rs`
- Modify: `crates/core/src/check/functions.rs`
- Test: `crates/core/tests/predicates.rs`

**Interfaces:**
- Consumes: parsed `File`, resolved function/type declarations, and `Budget`.
- Produces: `predicates::validate(file, errors, budget)` with complete reachable dependency, purity, and cycle diagnostics.

- [ ] **Step 1: Add failing validation regressions**

Add tests for mutation through a reachable helper, forward mutual recursion, an unknown conditional leading to I/O, finite helper loops, unreachable effects after return/known short-circuit, and `x - x` remaining `MissingEvidence`.

- [ ] **Step 2: Verify the new tests fail**

Run: `cargo test -p kakoi-core --test predicates pure_context -- --nocapture`

Expected: at least the newly added reachable-helper or mutation case fails.

- [ ] **Step 3: Extend dependency scanning**

Keep `pub(super) fn validate(file: &File<'_>, errors: &mut Vec<Diagnostic>, budget: &mut Budget)` and make its graph include resolved predicate/helper/type/write dependencies. Preserve an edge unless existing reference flow facts establish that it is unreachable; reject every reachable mutation or prohibited effect and every reachable SCC.

- [ ] **Step 4: Verify predicate validation**

Run: `cargo test -p kakoi-core --test predicates`

Expected: all predicate tests pass.

- [ ] **Step 5: Commit**

```bash
git add crates/core/src/check/predicates.rs crates/core/src/check/functions.rs crates/core/tests/predicates.rs
git commit -m "complete predicate purity and termination checks"
```

### Task 2: Lower ordered predicates into KIR membership checks

**Files:**
- Modify: `crates/core/src/check/predicates.rs`
- Modify: `crates/core/src/check/domains.rs`
- Modify: `crates/core/src/check.rs`
- Modify: `crates/core/src/ir.rs`
- Test: `crates/core/tests/predicates.rs`
- Test: `crates/core/tests/functions_execution.rs`

**Interfaces:**
- Consumes: ordered `ValidationStage` values and ordinary `Checker` expression/call lowering.
- Produces: private predicate function IDs and `Checker::membership` results that compose base/field checks before predicates with short-circuit control flow.

- [ ] **Step 1: Add failing dynamic membership tests**

Add an unrestricted integer `raw in Positive`, a record `raw in Period`, inherited predicates, nested pure helper calls, and a helper division error. Assert true/false output and error propagation rather than compile-time `UnsupportedCore`.

- [ ] **Step 2: Verify dynamic membership is unsupported**

Run: `cargo test -p kakoi-core --test predicates dynamic -- --nocapture`

Expected: failure with the predicate subset gap or incorrect membership result.

- [ ] **Step 3: Register private predicate functions**

Add a deterministic predicate-stage registry keyed by predicate `Span`. Assign function IDs after source functions, lower a single candidate parameter as contextual `value`, reuse ordinary expression and helper-call lowering, return `bool`, and keep the functions private.

- [ ] **Step 4: Compose predicate stages in membership lowering**

Extend `Checker::membership(at, candidate, domain)` so record fields remain ASCII ordered, later stages execute only after earlier true results, and an executed operation error propagates. Use `Inst::Call`, `Inst::Branch`, and `Inst::Param`; do not add a predicate-specific backend opcode.

- [ ] **Step 5: Verify KIR execution and IR validity**

Run: `cargo test -p kakoi-core --test predicates --test functions_execution`

Expected: all tests pass and `Program::verify` accepts generated private functions.

- [ ] **Step 6: Commit**

```bash
git add crates/core/src/check.rs crates/core/src/check/domains.rs crates/core/src/check/predicates.rs crates/core/src/ir.rs crates/core/tests/predicates.rs crates/core/tests/functions_execution.rs
git commit -m "lower dynamic where predicates into KIR"
```

### Task 3: Carry membership witnesses through strict flow

**Files:**
- Modify: `crates/core/src/check/flow.rs`
- Modify: `crates/core/src/check/flow/guards.rs`
- Modify: `crates/core/src/check/domains.rs`
- Modify: `crates/core/src/check/functions.rs`
- Test: `crates/core/tests/predicates.rs`
- Test: `crates/core/tests/records.rs`

**Interfaces:**
- Consumes: predicate-stage identities from `ValidationStages` and true/false paths from `Flow::split`.
- Produces: flow facts whose true membership branch records exact stage witnesses used by `Domain::guaranteed_by` and strict write checking.

- [ ] **Step 1: Add failing guarded-write and atomicity tests**

Test a guarded scalar assignment, guarded `Period` record assignment, the same writes outside the guard, reassignment after the guard, witness loss at a join, reversed and zero-length intervals, field-before-record failure, and a failed update preserving the prior value.

- [ ] **Step 2: Verify guarded dynamic writes fail**

Run: `cargo test -p kakoi-core --test predicates guarded -- --nocapture`

Expected: guarded dynamic candidates incorrectly report `MissingEvidence`.

- [ ] **Step 3: Add predicate-stage witnesses to flow facts**

Represent witnessed stage `Span`s alongside scalar, text, and record facts. On `Node::Membership`, attach all target predicate stages only to the true branch for a direct unchanged read. Intersect witnesses at joins and clear them on reassignment or unrelated evaluation.

- [ ] **Step 4: Consume witnesses at every strict boundary**

Update scalar/record destination checks, parameter checking, and return checking to accept a candidate only when its range/component facts and required predicate stages are all present. Stage candidate writes until the whole validation succeeds.

- [ ] **Step 5: Verify flow and record behavior**

Run: `cargo test -p kakoi-core --test predicates --test records --test function_flow`

Expected: all tests pass with the specified `ConstraintViolation`, `PredicateError`, and `MissingEvidence` ordering.

- [ ] **Step 6: Commit**

```bash
git add crates/core/src/check/flow.rs crates/core/src/check/flow/guards.rs crates/core/src/check/domains.rs crates/core/src/check/functions.rs crates/core/tests/predicates.rs crates/core/tests/records.rs
git commit -m "carry where predicate evidence through flow"
```

### Task 4: Qualify interpreter/native agreement

**Files:**
- Modify: `tests/native.py`
- Modify: `crates/llvm/tests/functions_execution.rs`
- Modify: `tests/installed_archive.py`
- Modify: `docs/KNOWN_LIMITS.md`

**Interfaces:**
- Consumes: completed predicate lowering and flow evidence.
- Produces: cross-backend fixtures and removal of obsolete predicate limitations.

- [ ] **Step 1: Add cross-backend reservation fixtures**

Cover a valid guarded `Period`, reversed and zero-length records, nested helper predicates, and a runtime division-error path. Assert identical stdout, stderr class, and exit status for interpreted and native execution.

- [ ] **Step 2: Run the focused backend matrix before implementation changes**

Run: `cargo test -p kakoi-llvm --test functions_execution`

Expected: at least one new dynamic predicate case fails.

- [ ] **Step 3: Extend native optimization coverage**

Run every predicate fixture at LLVM optimization levels 0, 1, 2, and 3 using the existing native test helpers; keep target selection controlled by the repository matrix.

- [ ] **Step 4: Update documented limits and installed archive smoke coverage**

Remove only limitations made obsolete by #158/#159 and add a packaged-compiler guarded record check.

- [ ] **Step 5: Run full verification**

Run: `cargo fmt --check`

Run: `cargo test --workspace`

Run: `python3 tests/native.py`

Run: `python3 tests/installed_archive.py --help`

Expected: formatting succeeds, the workspace passes, native predicate fixtures agree at all optimization levels, and the installed test entry point loads.

- [ ] **Step 6: Commit**

```bash
git add tests/native.py crates/llvm/tests/functions_execution.rs tests/installed_archive.py docs/KNOWN_LIMITS.md
git commit -m "qualify where predicates across backends"
```
