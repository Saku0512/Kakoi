# Installing a native Kakoi archive

Each candidate directory contains five files with the same `kakoi-VERSION+gREVISION-TRIPLE` stem: an archive (`.tar.gz` on Linux/macOS, `.zip` on Windows), `.sha256`, `.sbom.spdx.json`, `.dependencies.json`, and `.NOTICES.md`. The filename records the **compiler** version, 12 source commit digits and exact build target. The full commit is in the manifest and dependency metadata. The v0.2.0 candidate reports compiler version 0.2.0; the revision suffix identifies the exact tested build. Publication requires the approved main commit and the protected release workflow.

Choose the archive matching the machine. The installer requires Python 3.11+; Kakoi itself does not. The package includes `bin/kakoi`, `bin/kakoic`, the matching static runtime under `lib/kakoi`, examples, license/notice, and a manifest. Extract and install in a new, versioned directory outside the source checkout. Do not mix files from different triples or versions.

| Target triple | External LLVM tools | Native linker and headers/SDK | Runtime dependencies |
| --- | --- | --- | --- |
| `x86_64-unknown-linux-gnu` | LLVM 19 `opt`, `llc` | GCC, binutils, glibc headers | glibc and libgcc |
| `aarch64-unknown-linux-gnu` | LLVM 19 `opt`, `llc` | GCC, binutils, glibc headers | glibc and libgcc |
| `x86_64-unknown-linux-musl` | LLVM 19 `opt`, `llc` | GCC, binutils, musl headers | musl and compiler support libraries |
| `aarch64-unknown-linux-musl` | LLVM 19 `opt`, `llc` | GCC, binutils, musl headers | musl and compiler support libraries |
| `x86_64-apple-darwin` | LLVM 19 `opt`, `llc` | Xcode Command Line Tools clang and macOS SDK | macOS libSystem; build deployment baseline applies |
| `aarch64-apple-darwin` | LLVM 19 `opt`, `llc` | Xcode Command Line Tools clang and macOS SDK | macOS libSystem; build deployment baseline applies |
| `x86_64-pc-windows-msvc` | LLVM 19 `opt.exe`, `llc.exe` | LLVM 19 `clang.exe`, MSVC toolchain and Windows SDK | Windows libraries and Universal CRT/MSVC runtime |

Set `KAKOI_LLVM_BIN` to the LLVM `bin` directory if the tools are not on `PATH`; set `CC` when the native C linker is not found. `kakoi doctor` verifies the tools and native link. The `dependencies.json` alongside **each** archive records that target's external requirements, actual Rust toolchain host, locked Cargo license inventory, archive SHA-256, notice SHA-256 and SBOM SHA-256. Alpine's Rust host may use the `alpine` vendor while Kakoi reports the matching `unknown-linux-musl` target. The SPDX 2.3 SBOM records the archive and file hashes. The notice names the target, and its bytes are checked against `dependencies.json`. Neither LLVM nor the SDK/linker/system libraries are bundled.

## Linux and macOS

Run this block from the directory containing the five matching files. Replace the values with the actual archive stem and a fresh destination. Stop if the block fails; activate only after `doctor` and the clock succeed. `sha256sum` is available on Linux; on macOS use `shasum -a 256` instead.

```sh
name=kakoi-VERSION+gREVISION-TRIPLE
(
set -eu
archive="$name.tar.gz"
expected=$(cat "$name.sha256")
actual=$(sha256sum "$archive") # macOS: actual=$(shasum -a 256 "$archive")
test "$expected" = "$actual" || { echo 'Archive checksum or name mismatch' >&2; exit 1; }
mkdir "$name"
tar -xzf "$archive" --strip-components=1 -C "$name"
python3 "$name/install.py" install --prefix "$HOME/.local/opt/$name"
"$HOME/.local/opt/$name/bin/kakoi" doctor
"$HOME/.local/opt/$name/bin/kakoi" run "$HOME/.local/opt/$name/examples/clock.koi"
)
```

The clock prints `Saku 0`. To activate, prepend `$HOME/.local/opt/$name/bin` to `PATH` in your shell. To remove that version, remove its `PATH` entry and run:

```sh
python3 "$HOME/.local/opt/$name/install.py" uninstall --prefix "$HOME/.local/opt/$name"
```

The uninstall command refuses a directory containing added or modified files. A fresh archive can be used to recover the uninstaller if the installed script was damaged.

## Windows PowerShell

Run this in the directory containing the `.zip` and four matching metadata files. Set `$name` to the exact `x86_64-pc-windows-msvc` archive stem. Python 3.11+ is only needed for installation and removal. `Expand-Archive` creates the named subdirectory. The installer rejects other host targets, existing destinations and changed package bytes.

```powershell
$name = 'kakoi-VERSION+gREVISION-x86_64-pc-windows-msvc'
$archive = "$name.zip"
$expected = (Get-Content "$name.sha256" -Raw).TrimEnd("`r", "`n")
$actual = "{0}  {1}" -f (Get-FileHash $archive -Algorithm SHA256).Hash.ToLowerInvariant(), $archive
if ($expected -cne $actual) { throw 'Archive checksum or name mismatch' }
Expand-Archive -LiteralPath $archive -DestinationPath . -ErrorAction Stop
$prefix = Join-Path $HOME ".local\opt\$name"
python "$name\install.py" install --prefix $prefix
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
& "$prefix\bin\kakoi.exe" doctor
if ($LASTEXITCODE -ne 0) { throw 'Kakoi prerequisite check failed' }
& "$prefix\bin\kakoi.exe" run "$prefix\examples\clock.koi"
if ($LASTEXITCODE -ne 0) { throw 'Kakoi clock check failed' }
```

To activate, add `$prefix\bin` to the current session's `$env:PATH`. Remove the PATH entry before uninstalling:

```powershell
python "$prefix\install.py" uninstall --prefix $prefix
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
```

Uninstall requires the installed files and manifest to remain unchanged. Keep the matching archive and checksum for reinstallation.
