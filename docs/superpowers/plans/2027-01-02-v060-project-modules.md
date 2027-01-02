# Kakoi v0.6 Project and Module Foundation Implementation Plan

> **Required sub-skill:** Use `superpowers:executing-plans` to implement this
> plan task-by-task with `superpowers:test-driven-development`.

**Goal:** Implement issues #288–#293 as one compatible project/module
foundation and deliver one PR against `release/v0.6.0`.

**Spec:** `docs/superpowers/specs/2027-01-02-v060-project-modules-design.md`
and GitHub issues #288–#293.

**Architecture:** Add a strict project frontend to `kakoi-cli`. It discovers
and validates manifests, resolves canonical package/module graphs, checks
visibility, rewrites reachable declarations to canonical internal names and
then calls the unchanged `kakoi-core`/`kakoi-llvm` semantic pipeline. Keep the
single-file path intact.

**Tech Stack:** Rust 2024, `toml_edit`, `semver`, existing Kakoi core and LLVM
crates, Cargo tests, GitHub Actions.

---

### Task 1: Strict manifest model and project discovery

**Files:**
- Modify: `crates/cli/Cargo.toml`
- Create: `crates/cli/src/project.rs`
- Modify: `crates/cli/src/lib.rs`

1. Add failing unit tests for valid strict manifests, unknown/duplicate keys,
   invalid package names, full SemVer, exact edition, dependency shape,
   dependency-name mismatch and nearest/explicit manifest discovery.
2. Run the focused tests and confirm they fail because the project model is
   absent.
3. Implement source-located manifest parsing and canonical dependency loading,
   including duplicate-name and package-cycle checks.
4. Run the focused tests and the CLI crate tests.
5. Commit the manifest/project model.

### Task 2: Atomic `new` and `init` scaffolding

**Files:**
- Modify: `crates/cli/src/project.rs`
- Modify: `crates/cli/src/lib.rs`

1. Add failing filesystem tests for binary/library layouts, strict derived
   names, `--name`, occupied destinations, rollback and absence of `.git`.
2. Confirm the tests fail before command support exists.
3. Implement argument parsing and atomic scaffolding with deterministic
   `Kakoi.toml`, source and `.gitignore` contents.
4. Run focused tests and CLI tests.
5. Commit scaffolding.

### Task 3: Contextual module syntax and canonical graph

**Files:**
- Modify: `crates/core/src/parse.rs`
- Modify: `crates/core/src/parse/types.rs`
- Modify: `crates/cli/src/project.rs`

1. Add failing tests for contextual `pub`, import forms, path-derived modules,
   explicit reachability, symlink/path rejection, missing/private imports,
   module cycles, direct-dependency boundaries and deterministic order.
2. Confirm parser/graph failures.
3. Teach the parser to accept contextual visibility and implement the project
   surface scanner, canonical resolver and source composer.
4. Run focused core and CLI tests.
5. Commit module syntax and graph support.

### Task 4: Cross-module compilation and nominal identity

**Files:**
- Modify: `crates/cli/src/project.rs`
- Modify: `crates/cli/src/diagnostics.rs`

1. Add failing integration tests for public/private functions and types,
   aliases, equal-shaped distinct types, diamond identity, private type leaks,
   field visibility and stable project diagnostic ordering.
2. Confirm the tests fail on the incomplete composer.
3. Implement canonical name composition, visibility validation, public API
   leak checks, source maps and project diagnostic rendering.
4. Run focused tests, then core and CLI tests.
5. Commit cross-module compilation.

### Task 5: Project `check`, `build`, `run`, cache and `clean`

**Files:**
- Modify: `crates/cli/src/lib.rs`
- Modify: `crates/cli/src/project.rs`

1. Add failing command tests for implicit/explicit discovery, target selection,
   entry validation, atomic artifacts, cache invalidation, library-only builds,
   stale-artifact refusal, `-o` rejection and scoped clean.
2. Confirm command tests fail.
3. Implement project command dispatch, standard target enumeration, internal
   fingerprints, atomic builds and execution of the just-built artifact.
4. Run focused tests and the CLI test suite.
5. Commit project commands.

### Task 6: Specification, migration guide and conformance fixtures

**Files:**
- Modify: `docs/language-specification.md`
- Modify: `docs/compiler.md`
- Modify: `docs/guide.md`
- Modify: `docs/guide.ja.md`
- Modify: `docs/KNOWN_LIMITS.md`
- Create: `examples/hello_world/Kakoi.toml`
- Create: `examples/hello_world/src/main.koi`

1. Add runnable conformance tests for documented positive and negative project
   fixtures; confirm missing fixtures fail.
2. Document edition 0.4.0, project layout, module/visibility rules, migration,
   command behavior and the remaining #294/#295 limits.
3. Add the standard `hello_world` project and make the fixture tests pass.
4. Run documentation/link checks selected by repository scripts.
5. Commit documentation and fixtures.

## Final verification

Run and read all output from:

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --locked --workspace
sh scripts/candidate.sh /tmp/kakoi-v060-project-candidate
```

Expected: every command exits 0. Review the complete branch against #288–#293,
fix every Critical or Important finding with a RED→GREEN regression test, push
`feature/v0.6-project-modules`, open one PR against `release/v0.6.0`, and wait
for all required GitHub checks.

## Review focus

Review strict-manifest rejection, path canonicalization and symlink boundaries,
direct-vs-transitive dependency access, import ambiguity, contextual-keyword
compatibility, nominal identity across aliases/diamonds, source-map accuracy,
artifact atomicity and stale-cache execution.
