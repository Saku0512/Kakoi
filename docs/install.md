# Installing Kakoi on Linux

The tested baseline is Debian 13 on x86-64 with glibc 2.41. Install the external LLVM 19.1.7 tools, GCC, binutils and glibc development files. The package supplies both commands and the matching static Kakoi runtime. Consumers need neither Cargo nor Coq. Executables still depend on system libraries, including glibc and libgcc.

```sh
sudo apt-get install llvm-19 gcc binutils libc6-dev
```

In a directory containing the archive and its matching checksum from the release, set the version to the compiler version you downloaded. The commands below match the compiler archive for v0.1.0. Run the block together. It compares the digest **and filename** with the release checksum, requires a fresh directory and stops on the first failure.

```sh
version=0.1.0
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
    unset KAKOI_RUNTIME
    "$prefix/bin/kakoi" doctor
    "$prefix/bin/kakoi" run "$prefix/examples/clock.koi"
)
```

Only after the checks succeed and print `Saku 0`, activate this installation in the same shell.

```sh
unset KAKOI_RUNTIME
export PATH="$prefix/bin:$PATH"
```

Keep `bin` and `lib/kakoi` together. The archive includes LICENSE for original Kakoi work and THIRD_PARTY_NOTICES.md for its dependencies. If needed, point `KAKOI_LLVM_BIN` at a directory containing `opt` and `llc`, and set `CC` to a C compiler executable.

To upgrade, verify and unpack a fresh version into its own directory. Switch the PATH entry after the new doctor and clock checks succeed. Restore the previous PATH to roll back. To uninstall, remove the PATH entry from your shell profile and delete only that version's directory under `$HOME/.local/opt`. Existing linked programs do not need that directory.
