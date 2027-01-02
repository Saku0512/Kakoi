# Kakoi v0.6 Project and Module Foundation

This document records the implementation boundary for GitHub issues #288–#293.
The issue bodies remain authoritative for individual acceptance criteria.

## Architecture

The existing single-file compiler remains the semantic backend. A new project
layer owns manifest discovery, strict manifest validation, path-dependency
resolution, module discovery, visibility checking, import-cycle detection and
source mapping. It lowers each selected target's reachable module graph into a
deterministic, canonical single compilation unit before invoking the existing
checker and LLVM backend.

Canonical declaration names are derived from the canonical package and module
identity, not from an import spelling. This lets repeated and diamond imports
share nominal identity while declarations with the same source spelling in
different modules remain distinct.

The project layer is intentionally private to the compiler in v0.6.0. It does
not publish a library ABI or a reusable object format.

## Compatibility boundary

- Source-file commands keep their existing behavior and use language edition
  0.4.0 implicitly.
- Project commands require `Kakoi.toml` and edition `"0.4.0"`.
- `pub`, `use`, `as`, and `test` remain contextual words.
- The single-file checker and LLVM lowering stay the final semantic authority.

## Project boundary

- `Kakoi.toml` accepts only strict `[package]` and `[dependencies]` tables.
- Package names, SemVer versions, editions, dependency shapes and dependency
  names are validated before source loading.
- Project commands discover the nearest manifest or accept
  `--manifest-path`; `clean` removes only that project's `target` directory.
- `new` and `init` stage a complete scaffold before moving it into place, do
  not create Git repositories and do not overwrite user files.

## Module boundary

- Module identity comes from a validated, non-symlink source path.
- Only explicitly imported modules are reachable.
- Imported declarations must be `pub`; unmarked declarations and fields are
  private.
- Imports are file-scoped and precede declarations. Wildcard, grouped and
  re-export syntax is rejected.
- The resolver detects package cycles before source work and module cycles in
  the declaration phase.

## Command boundary

- `check` checks all standard targets; `build` emits all executable targets;
  `run` selects `src/main.koi` unless `--bin NAME` is supplied.
- Executables are replaced atomically at `target/<target-name>` only after a
  successful build.
- Internal fingerprints live under `target/.kakoi` and cover compiler build,
  edition, host, optimization, manifests and reachable source.
- Project diagnostics retain the existing source phase and status rules while
  adding package/module/source-map context.

## Deferred work

Project formatting and the complete `test fn` runner are owned by #294 and
#295. The module and command APIs in this change reserve their paths and test
namespace so those issues can extend them without changing project identity.
