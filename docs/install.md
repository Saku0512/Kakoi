# Installing Kakoi on Linux

This guide covers the Debian x86-64 **CI verification archive** for compiler v0.2.0. It is not the revision-qualified native archive published in a release. To install a published v0.2.0 native archive, follow the [native distribution guide](https://github.com/Saku0512/Kakoi/blob/main/docs/native_distribution.md) and use the matching installer and metadata. For the currently published v0.1.0 compiler, follow the [0.1.0 installation guide](https://github.com/Saku0512/Kakoi/blob/main/docs/install-v0.1.0.md).

The tested baseline is Debian 13 on x86-64 with glibc 2.41. Install the external LLVM 19.1.7 tools, GCC, binutils and glibc development files. The package supplies both commands and the matching static Kakoi runtime. Consumers need neither Cargo nor Coq. Executables still depend on system libraries, including glibc and libgcc.

```sh
sudo apt-get install llvm-19 gcc binutils libc6-dev
```

In a directory containing the CI verification archive and its matching checksum, set the version to the compiler version you downloaded. The commands below match the Debian verification archive for v0.2.0. Run the block together. It compares the digest **and filename** with the checksum, requires a fresh directory and stops on the first failure.

```sh
version=0.2.0
name="kakoi-$version-x86_64-unknown-linux-gnu"
prefix="$HOME/.local/opt/$name"
(
    set -eu
    expected=$(cat "$name.tar.sha256")
    actual=$(sha256sum "$name.tar.gz")
    if [ "$expected" != "$actual" ]; then
        echo "Checksum mismatch for $name.tar.gz" >&2
        exit 1
    fi
    mkdir -p "$HOME/.local/opt"
    mkdir "$prefix"
    tar -xzf "$name.tar.gz" --strip-components=1 -C "$prefix"
    unset KAKOI_RUNTIME KAKOI_TEST_RANKS
    "$prefix/bin/kakoi" doctor
    "$prefix/bin/kakoi" run "$prefix/examples/clock.koi"
    "$prefix/bin/kakoi" run "$prefix/examples/battle.koi" --seed 2026 -O2
)
```

The clock prints `Saku 0`. The battle starts with 25 HP. With seed `2026` it prints the following transcript. Replacing `-O2` with `--interpret`, `-O0`, `-O1` or `-O3` should give the same result.

```text
Turn 1 damage 4 HP 21
Turn 2 damage 6 HP 15
Turn 3 damage 5 HP 10
Turn 4 damage 2 HP 8
Turn 5 damage 1 HP 7
Survived
```

After the checks succeed and both outputs match, activate this installation in the same shell.

```sh
unset KAKOI_RUNTIME KAKOI_TEST_RANKS
export PATH="$prefix/bin:$PATH"
```

To follow the packaged examples, change to the extracted directory with `cd "$prefix"`. Open `docs/guide.md` for English or `docs/guide.ja.md` for Japanese. The guides include two checks that deliberately exit with 1. The bundled `docs/compatibility.md` lists supported features, diagnostic formats, work limits and exit codes. Compiler v0.2.0 targets a subset of language v0.3.0 with extensions disabled.

Keep `bin` and `lib/kakoi` together. The archive includes LICENSE for original Kakoi work and THIRD_PARTY_NOTICES.md for its dependencies. If needed, point `KAKOI_LLVM_BIN` at a directory containing `opt` and `llc`, and set `CC` to a C compiler executable.

To upgrade, verify and unpack a fresh version into its own directory. Switch the PATH entry after doctor and both examples succeed. Restore the previous PATH to roll back. To uninstall, remove the PATH entry from your shell profile and delete only that version's directory under `$HOME/.local/opt`. Existing linked programs do not need that directory.
