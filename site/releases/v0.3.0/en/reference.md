# Reference

Use this directory when you need an exact rule, supported compiler behavior, command syntax, or stable diagnostic. For explanation and exercises, start with [The Kakoi Book](/Kakoi/en/learn/).

## Language specification {#language}

The [complete language specification](/Kakoi/en/reference/language/) is normative for language edition v0.3.0. It contains lexical rules, grammar, type and expression rules, constraints, static decisions, boundary behavior, sets, sampling, extensions, diagnostics, and conformance limits.

The shorter [Language overview](/Kakoi/en/language/) maps major ideas to Book chapters and exact specification anchors; it does not replace the specification.

## Compiler implementation {#compiler}

The [compiler reference](/Kakoi/en/reference/compiler/) defines what the v0.3.0 candidate actually accepts and executes: installation, supported source, interpretation and native lowering, formatting, REPL behavior, diagnostics, work limits, and verification boundaries.

Use this document—not the language grammar—to decide whether a valid edition feature is implemented in the selected binary.

## Command line {#cli}

The [CLI command reference](/Kakoi/en/reference/cli/) gives copyable forms for setup checks, checking, interpreted and native runs, and executable builds. The [Tools overview](/Kakoi/en/tools/) selects a workflow and points back to exact command contracts.

## Diagnostics {#diagnostics}

The [Diagnostics directory](/Kakoi/en/diagnostics/) maps stable codes such as `ConstraintViolation`, `MissingEvidence`, `WrongType`, and `ResourceLimit` to their meaning and repair direction. Use JSON diagnostics for automation and `kakoi explain CODE` for offline help.

## Which source wins? {#authority}

- Syntax and observable language behavior: language specification.
- Supported source, resource limits, backend, and tool behavior: compiler reference.
- Command spelling and flags: CLI reference.
- Learning path and examples: Book, checked against the sources above.
