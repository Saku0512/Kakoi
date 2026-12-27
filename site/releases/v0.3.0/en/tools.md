# Tools

Kakoi uses one command-line driver for checking, interpreting, native builds, formatting, interactive work, diagnostics, and toolchain inspection. This page chooses a workflow; the [CLI command reference](/Kakoi/en/reference/cli/) owns exact invocation forms.

## Check before execution {#check}

`kakoi check` parses, resolves, and checks a module without running it or producing an executable. A successful check is silent. Add `--declarations` for a declaration fragment without an executable `main`, and use `--diagnostic-format=json` in automation. See [Check and run](/Kakoi/en/reference/cli/#check-run) and the [compiler result contract](/Kakoi/en/reference/compiler/#results-and-limits).

## Interpret or run natively {#run}

`kakoi run --interpret` selects the typed interpreter after checking. In a full command, place the source path after `run`, for example `kakoi run examples/clock.koi --interpret`.

`kakoi run FILE -O0` checks, lowers, links, and executes a temporary native program. `-O1` through `-O3` select other native optimization levels; they cannot be combined with `--interpret`. Both paths must preserve the same observable result. See [Check and run](/Kakoi/en/reference/cli/#check-run) and the [compiler reference](/Kakoi/en/reference/compiler/).

## Build a native artifact {#build}

`kakoi build` creates an executable without running it. Use `-o PATH` for the output and one `-O0` through `-O3` level. The target is the current supported host toolchain. See [Build an executable](/Kakoi/en/reference/cli/#build).

## Format and work interactively {#format-and-repl}

`kakoi fmt` rewrites source to the canonical layout. `--check` makes no change, returning 0 when unchanged and 6 when formatting would change. `kakoi repl` retains successful declarations and bindings across inputs; `:reset` clears the session and `:quit` exits. Exact behavior and supported syntax are documented in the [compiler reference](/Kakoi/en/reference/compiler/).

## Explain and inspect {#explain-and-doctor}

`kakoi explain` accepts one stable diagnostic code and prints an offline explanation with a checkable example. `kakoi doctor` checks the local compiler, LLVM tools, linker, and runtime prerequisites. Use [Check your setup](/Kakoi/en/reference/cli/#check-setup), and return to [Install](/Kakoi/en/setup/) when a prerequisite is missing.

## Test and reproduce {#test-and-reproduce}

`sh scripts/check.sh` runs the repository's complete check workflow from a source checkout; it is a repository script, not a `kakoi` subcommand. For a single documented example, prefer explicit `check` and both `run` paths. Add `--seed N` to replay draws, record `kakoi --version`, and compare stdout, stderr, and exit status.

Tools report what the current compiler implements. For the language definition—including valid features outside that subset—use the [complete language specification](/Kakoi/en/reference/language/).
