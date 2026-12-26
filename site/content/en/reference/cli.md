# CLI commands

Run commands from a checkout of the repository after installing the source compiler.

## Check your setup {#check-setup}

`kakoi doctor` checks the local LLVM and linker tools. `kakoi --version` prints the compiler version; it does not identify the language edition.

## Check and run {#check-run}

```sh
kakoi check examples/clock.koi
kakoi run examples/clock.koi --interpret
kakoi run examples/clock.koi -O0
```

`--interpret` uses the typed IR interpreter. `-O0` selects the native path. For the complete option reference, use [the compiler guide](https://github.com/Saku0512/Kakoi/blob/release/v0.3.0/docs/compiler.md).

## Build an executable {#build}

```sh
kakoi build examples/clock.koi -o clock
./clock
```
