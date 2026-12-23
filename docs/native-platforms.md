# v0.2.0 native platform qualification

This page describes the **source-built v0.2.0 development compiler**. The
published v0.1.0 archive still follows [its Linux installation guide](install.md).
Target-specific v0.2.0 release archives and installation instructions are
tracked separately in #122. A successful source build is not a release
qualification or a promise that an archive has been published.

The [native platform workflow](../.github/workflows/portability.yml) covers
six hosts, and the [Native compiler workflow](../.github/workflows/compiler.yml)
covers Debian 13 x86-64 GNU/Linux. Together they build the compiler and
matching static runtime on all seven targets. The six platform jobs install
the two commands and archive into a new directory whose path contains spaces
and Unicode, run `doctor`, `check`, interpreted and native execution, and emit
a native object and executable. The platform qualification also compares
`-O0` through `-O3` with the interpreter for a normal program, seeded replay
and a runtime failure. It checks compile-time JSON diagnostics, missing tools
and a foreign executable format. On musl it inspects both the installed driver
and linked program plus the runtime archive for a glibc interpreter,
`libc.so.6` dynamic dependencies and versions supplied by `libc.so.6`.
On macOS it records the compiler and generated executable's Mach-O minimum OS
and SDK versions from `LC_BUILD_VERSION` or `LC_VERSION_MIN_MACOSX`.

| Native target | CI host baseline | C linker driver | Runtime archive |
| --- | --- | --- | --- |
| `x86_64-unknown-linux-gnu` | Debian 13 x86-64 in the Native compiler workflow | `cc` (GCC and glibc development files) | `libkakoi_runtime.a` |
| `aarch64-unknown-linux-gnu` | Debian 13 ARM64 container on Ubuntu 24.04 ARM64; [CI snapshot](https://github.com/Saku0512/Kakoi/actions/runs/51305947860/job/158492540671): Debian 13.8, glibc 2.41, GNU ld 2.44 | `cc` (GCC 14.2 and glibc development files) | `libkakoi_runtime.a` |
| `x86_64-unknown-linux-musl` | Alpine 3.23 on Ubuntu 24.04 x86-64 | `cc` (GCC and musl development files) | `libkakoi_runtime.a` |
| `aarch64-unknown-linux-musl` | Alpine 3.23 on Ubuntu 24.04 ARM64 | `cc` (GCC and musl development files) | `libkakoi_runtime.a` |
| `x86_64-apple-darwin` | `macos-15-intel` with its Xcode SDK and Command Line Tools | `clang` | `libkakoi_runtime.a` |
| `aarch64-apple-darwin` | `macos-15` on Apple silicon with its Xcode SDK and Command Line Tools | `clang` | `libkakoi_runtime.a` |
| `x86_64-pc-windows-msvc` | `windows-2025`; [CI snapshot](https://github.com/Saku0512/Kakoi/actions/runs/51305947860/job/158492540715): MSVC 14.52.37025 and Windows SDK 10.0.26100.0 | LLVM 19 `clang.exe` using the MSVC linker | `kakoi_runtime.lib` |

The platform workflow records the actual OS, libc, compiler, linker, SDK and
Mach-O deployment versions in each job log. This table names the selected CI
images, not minimum supported versions. The Linux GNU compiler still needs
the native glibc and linker at build time; musl packages must not require a
glibc loader or `libc.so.6`. Alpine ARM64's `libgcc_s.so.1` can itself supply
a `GLIBC_2.0`-named symbol version without requiring glibc.
macOS requires the native Xcode tools and SDK. Windows requires the MSVC
toolchain and Windows SDK as well as the pinned LLVM tools; a MinGW shell or
GNU target is not part of this release contract.

## Build and check a native installation

Use Rust 1.85 or later, the locked workspace dependencies, LLVM **19.1.7**
(`opt` and `llc`), a native C linker and Python 3.9 or later. Build both the
compiler and runtime from the same checkout on the target host:

```sh
cargo build --locked --workspace --release
python3 -B tests/platform_smoke.py target/release
```

On Windows, use `python -B tests/platform_smoke.py target/release` in a shell
with the Visual Studio build tools available. The test stages `kakoi`,
`kakoic` and the archive under `bin` and `lib/kakoi` in a temporary directory;
it does not publish an installation. For manual use, keep those three products
together in the same layout and run `kakoi doctor` before building a program.
Set `KAKOI_LLVM_BIN` to the directory containing a matching `opt`/`llc` pair
when they are not on `PATH`. Override `CC` only with a native compiler driver.

`doctor` reports the target triple and each missing LLVM, linker or runtime
component with a repair hint. An LLVM executable for another OS or CPU cannot
run on this host and is diagnosed as a tool architecture or executable-format
error. A linker's output is separately checked against the target's ELF,
Mach-O or PE/COFF architecture before it can be executed or published.

Developer-built macOS binaries and future downloaded unsigned archives may be
quarantined by Gatekeeper. No code signature or notarization is provided by
this source-build workflow. The release packaging and signing contract is
tracked under #122 and #124.
