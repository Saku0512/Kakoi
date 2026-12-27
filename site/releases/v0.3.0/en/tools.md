# Tools

Kakoi keeps checking, execution, native builds, formatting, and explanations behind one command-line interface.

## Work with a source file {#source-workflow}

Use `kakoi check` before execution, `kakoi run --interpret` for the interpreter, and `kakoi build` for a native artifact. The [CLI command reference](/Kakoi/en/reference/cli/) lists the commands and the [compiler reference](/Kakoi/en/reference/compiler/) explains their results and limits.

## Inspect the toolchain {#toolchain}

Run `kakoi doctor` to inspect the local compiler, LLVM, linker, and runtime setup. The [Install guide](/Kakoi/en/setup/) lists supported hosts and prerequisites.
