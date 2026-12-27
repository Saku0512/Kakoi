# Next steps

## Learning objective {#learning-objective}

Know where the Book ends, where normative language rules begin, and how to verify compiler behavior without confusing a specification feature with an implemented one.

## Choose the right document {#documentation-map}

- [Language specification](/Kakoi/en/reference/language/) defines the v0.3.0 syntax, static decisions, value sets, observable behavior, extensions, and conformance obligations.
- [Compiler reference](/Kakoi/en/reference/compiler/) documents the selected implementation, supported subset, native targets, optimization contract, work limits, and release qualification.
- [CLI reference](/Kakoi/en/reference/cli/) is the exact command directory for `check`, `run`, `build`, `fmt`, `test`, `repl`, `doctor`, and `explain`.
- [Tools](/Kakoi/en/tools/) gives the shorter workflow-oriented entry points.
- [Diagnostics](/Kakoi/en/diagnostics/) maps stable codes to causes and repairs.

The Book teaches the model and a useful path through it. When a corner case affects acceptance or observable output, the specification is authoritative. When the question is whether today's binary supports that feature or flag, the compiler and CLI references are authoritative.

## Verify an example {#verify-examples}

```text
kakoi --version
kakoi check example.koi
kakoi run example.koi --interpret
kakoi run example.koi -O0
```

Record the compiler revision when comparing results. Use `--seed` for programs with draws, JSON diagnostics for automation, and both execution paths when qualifying observable behavior. A successful example proves only that case on that build.

## Conformance and roadmap boundaries {#boundaries}

Language edition v0.3.0 includes core rules and separately gated extensions. The compiler v0.3.0 candidate implements a documented subset; some arrays, counted draws, weighted sampling, `float`, `rational`, and extension behaviors remain outside executable coverage. `UnsupportedCore` is an implementation boundary, not a rewrite of the language definition.

Conformance tests, Rust tests, and selected Coq comparisons increase confidence but do not prove the entire compiler, LLVM lowering, runtime, or all generated binaries. Consult the repository roadmap for planned implementation milestones; do not infer delivery dates from language syntax.

## Build a project model {#project-model}

Start from domain vocabulary rather than storage primitives:

1. name concepts that must not mix;
2. state their valid domains and component types;
3. decide which failures are rejected, repaired, or handled as ordinary input;
4. keep membership guards close to unchanged candidates;
5. test accepted boundaries, rejected boundaries, and implementation limits;
6. document why each explicit `base` or corrective policy is semantically valid.

## Common mistake {#common-mistake}

Do not treat a Book summary, compiler support table, or roadmap item as a substitute for the normative rule. Each document answers a different question.

## Exercise {#exercise}

Choose one small domain from your own project. Write its named types and constraints, list two accepted and two rejected boundaries, identify any feature outside the candidate compiler, and link every open question to the exact reference section.

## Reference {#reference}

Finish with [Conformance and limits](/Kakoi/en/reference/language/#conformance-and-limits), then keep the complete language, compiler, and CLI references beside your code.

## Next chapter {#next}

Return to [The Kakoi Book](/Kakoi/en/learn/) as a directory, or move directly into the [complete Reference](/Kakoi/en/reference/).
