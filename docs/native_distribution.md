# Installing a native Kakoi archive

Each candidate directory contains five files with the same `kakoi-VERSION+gREVISION-TRIPLE` stem: an archive (`.tar.gz` on Linux/macOS, `.zip` on Windows), `.sha256`, `.sbom.spdx.json`, `.dependencies.json`, and `.NOTICES.md`. The filename records the **compiler** version, 12 source commit digits and exact build target. The full commit is in the manifest and dependency metadata. The v0.4.0 candidate reports compiler version 0.4.0; the revision suffix identifies the exact tested build. Publication requires the approved main commit and the protected release workflow.

Choose the archive matching the machine. The manual archive installer requires Python 3.11+; the public Linux/macOS installer and Kakoi itself do not. The package includes `bin/kakoi`, `bin/kakoic`, the matching static runtime under `lib/kakoi`, examples, license/notice, and a manifest. Extract and install in a new, versioned directory outside the source checkout. Do not mix files from different triples or versions.

| Target triple | External LLVM tools | Native linker and headers/SDK | Runtime dependencies |
| --- | --- | --- | --- |
| `x86_64-unknown-linux-gnu` | LLVM 19 `opt`, `llc` | GCC, binutils, glibc headers | glibc and libgcc |
| `aarch64-unknown-linux-gnu` | LLVM 19 `opt`, `llc` | GCC, binutils, glibc headers | glibc and libgcc |
| `x86_64-unknown-linux-musl` | LLVM 19 `opt`, `llc` | GCC, binutils, musl headers | musl and compiler support libraries |
| `aarch64-unknown-linux-musl` | LLVM 19 `opt`, `llc` | GCC, binutils, musl headers | musl and compiler support libraries |
| `x86_64-apple-darwin` | LLVM 19 `opt`, `llc` | Xcode Command Line Tools clang and macOS SDK | macOS libSystem; build deployment baseline applies |
| `aarch64-apple-darwin` | LLVM 19 `opt`, `llc` | Xcode Command Line Tools clang and macOS SDK | macOS libSystem; build deployment baseline applies |
| `x86_64-pc-windows-msvc` | LLVM 19 `opt.exe`, `llc.exe` | LLVM 19 `clang.exe`, MSVC toolchain and Windows SDK | Windows libraries and Universal CRT/MSVC runtime |

Set `KAKOI_LLVM_BIN` to the LLVM `bin` directory if the tools are not on `PATH`; set `CC` when the native C linker is not found. `kakoi doctor` verifies the tools and native link. The `dependencies.json` alongside **each** archive records that target's external requirements, actual Rust toolchain host, locked Cargo license inventory, archive SHA-256, notice SHA-256 and SBOM SHA-256. Alpine's Rust host may use the `alpine` vendor while Kakoi reports the matching `unknown-linux-musl` target. The SPDX 2.3 SBOM records the archive SHA-256 and each archived file's SHA-1 and SHA-256. Registry Cargo dependencies carry Package URLs; workspace crates and the Rust standard library do not claim crates.io identities. The notice names the target, and its bytes are checked against `dependencies.json`. Neither LLVM nor the SDK/linker/system libraries are bundled.

The version 2 dependency inventory also records the exact target, release profile, selected Cargo features, and direct normal/build edges. The SBOM follows those edges from the shipped `kakoi-cli` and `kakoi-runtime` roots; qualification-only workspace members have prerequisite links. `build-only` describes the dependency path, not an object-level link claim. The inventory records the observed LLVM, linker, SDK and runtime-library baselines when the build host exposes them, plus the `ldd` or `otool` linkage output where available. A missing version is `null` with an explanation; inspect the destination host for unrecorded library versions. The static `system` descriptions identify requirements, not bundled packages.

The distribution package's SPDX `OTHER` external reference names the matching `NAME.dependencies.json` beside the SBOM. That relative pointer has no checksum to avoid a circular digest: the inventory instead records both the exact SBOM SHA-256 and archive SHA-256. Compare those digests, the target triple, full source revision, archive sidecar and notice SHA-256 before using the pair. The package's `NOASSERTION` license reflects the archive's mix of Kakoi MIT code and separately licensed components; workspace MIT conclusions are supported by `LICENSE`, while external crate declarations are checked against the reviewed notices without inventing concluded licenses. The source commit and repository identify the Kakoi build; upstream crate suppliers and exact Rust standard-library object origins are not asserted. Release attestations establish publication origin separately from these hashes.

## Public Linux and macOS installer

The project site serves a POSIX `install.sh` that selects the architecture and, on Linux, GNU or musl libc. It resolves the latest published stable tag once, downloads assets only from that tag, and verifies the release checksums, archive metadata, and extracted files before activation. On an interactive terminal it shows a compact framed banner, five-step progress meter and completion panel. Color is used only when `NO_COLOR` is unset; piped output and logs are plain text, and errors go to stderr. It installs into `$HOME/.local/opt/kakoi/versions` and puts managed launchers in `$HOME/.local/bin`. It needs `curl`, `tar`, `awk`, and `sha256sum` (or `shasum`); no Python, Bash, jq, sudo, or interactive input is required.

```sh
curl -fsSL https://saku0512.github.io/Kakoi/install.sh | sh
export PATH="$HOME/.local/bin:$PATH"
kakoi doctor
```

For a reproducible installation, save the same script first and pin a release tag. The version is read from the published asset name, while the full revision and selected target must match its metadata:

```sh
curl -fsSL https://saku0512.github.io/Kakoi/install.sh -o install.sh
sh install.sh install v0.3.0
```

To activate an already installed version, run `sh install.sh rollback v0.3.0`. To remove an installed version, run `sh install.sh uninstall v0.3.0`; omitting the version removes the active one. Removal checks the package manifest and refuses modified files. Set `KAKOI_INSTALL_PREFIX` to an absolute directory to use an alternate user-owned prefix. A failed download or checksum does not replace the active version. Running the same install again keeps the same version active.

An installation managed by this public installer can run `kakoi upgrade` on Linux and macOS. The command discovers a published stable **compiler** release (not a language-edition tag), verifies the release's tag commit, then passes the pinned tag and revision to its embedded copy of the installer. The installer checks `SHA256SUMS`, the archive sidecar, target and revision metadata, every package file, and `kakoi doctor` before switching the managed launchers. The previous version remains available for `sh install.sh rollback vX.Y.Z`. An interrupted download, invalid metadata or failed doctor leaves it active. The command finds the install prefix from its own managed package path, including a custom `KAKOI_INSTALL_PREFIX`; it does not require `sudo`. A manually extracted archive or source-built compiler reports that its package manager or the public installer must perform the upgrade.

Release discovery uses HTTPS requests with a five-second limit each and caches the stable tag and commit for six hours in `$XDG_CACHE_HOME/kakoi/stable-release.json` (or `$HOME/.cache/kakoi/stable-release.json`). Set `KAKOI_OFFLINE=1` to suppress network activity; an explicit upgrade then reports that downloads are unavailable and leaves the installation untouched. A cached or network release at or below the installed compiler version results in an already-current message.

Interactive `kakoi check`, `build`, and `run` (and `kakoic` builds) show one short compiler update notice on stderr per six hours when a newer stable release is cached. A stale or absent cache is refreshed in a background process, so the current compilation does not wait for the release API; a newly found version appears on a later invocation. Failed API requests are also throttled for six hours. The notice is suppressed in CI, offline mode, non-terminal output, and JSON diagnostics. Set `KAKOI_NO_UPDATE_NOTIFIER=1` to opt out. Compiler release versions are independent of the pinned Kakoi language version reported by `--version`.

## Manual Linux and macOS archive installation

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

Download the `kakoi-VERSION+gREVISION-x86_64-pc-windows-msvc.msi` and its `.msi.sha256` sidecar from the **same published release**. Compare `(Get-FileHash -Algorithm SHA256 .\kakoi-VERSION+gREVISION-x86_64-pc-windows-msvc.msi).Hash.ToLowerInvariant()` with the digest in the sidecar before double-clicking the MSI. The installer needs no Python and installs per user under `%LOCALAPPDATA%\Saku0512\Kakoi` by default. The feature customization dialog also offers a directory choice.

The published v0.4.0 MSI adds its `bin` directory to the user PATH only if the PATH feature is selected. Starting with the v0.5.0 MSI, that feature is selected by default; deselect it during setup if you do not want the user PATH changed. Windows Apps lists Kakoi and can remove it. A newer compiler version upgrades the installed version; MSI removal deletes its own files and leaves unrelated files alone. External LLVM 19, MSVC tools and Windows SDK remain prerequisites for native compilation.

The MSI metadata explicitly records `code_signing: unsigned`. Windows may show an unknown-publisher or Microsoft Defender SmartScreen warning for an unsigned downloaded MSI; inspect the checksum and source release before deciding whether to run it. Do not treat a release attestation as an Authenticode signature. The v0.5.0 PATH default applies only to the new MSI, not to the already published v0.4.0 asset.

For an MSI-managed installation, run `kakoi upgrade` in PowerShell or Command Prompt. It checks the stable tag and commit, downloads the x64 MSI, `candidate.json`, `SHA256SUMS`, the MSI sidecar and MSI metadata into a private temporary directory, and compares SHA-256 values, version, target and revision. It then hands the MSI to a temporary helper so the running `kakoi.exe` can exit before Windows Installer replaces it. The command's exit status covers verification and helper launch; the helper prints the final install, cancellation, restart or failure result to the same terminal afterward. The installer retains the current install directory and whether the user PATH feature is selected. A normal session shows Windows Installer progress and allows cancellation; CI uses silent mode. If another Kakoi process holds installed files open, Windows Installer may request a restart or fail and roll back; close that process and retry. The MSI is currently unsigned. Source-built and manually extracted compilers still require a manual upgrade.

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
