# Install Kakoi

This guide covers compiler v0.3.0. The POSIX installer always selects the latest stable release, so confirm that the [release page](https://github.com/Saku0512/Kakoi/releases) lists v0.3.0 before expecting that compiler. The v0.3.0 distribution also provides the Windows MSI described below. Use archives, installers and metadata only from the same release.

## Supported hosts and prerequisites {#prerequisites}

| Host | Package selected | External tools for native compilation |
| --- | --- | --- |
| Linux x86-64, GNU libc | `x86_64-unknown-linux-gnu` | LLVM 19 `opt`/`llc`, GCC, binutils, glibc headers |
| Linux ARM64, GNU libc | `aarch64-unknown-linux-gnu` | LLVM 19 `opt`/`llc`, GCC, binutils, glibc headers |
| Linux x86-64, musl libc | `x86_64-unknown-linux-musl` | LLVM 19 `opt`/`llc`, GCC, binutils, musl headers |
| Linux ARM64, musl libc | `aarch64-unknown-linux-musl` | LLVM 19 `opt`/`llc`, GCC, binutils, musl headers |
| macOS Intel | `x86_64-apple-darwin` | LLVM 19 `opt`/`llc`, Xcode Command Line Tools and macOS SDK |
| macOS Apple Silicon | `aarch64-apple-darwin` | LLVM 19 `opt`/`llc`, Xcode Command Line Tools and macOS SDK |
| Windows x86-64 | `x86_64-pc-windows-msvc` | LLVM 19 `opt.exe`/`llc.exe`/`clang.exe`, MSVC and Windows SDK |

Install the tools listed for your host separately. The installers do not bundle them. `kakoi doctor` checks the native build setup. Linux/macOS installation needs `curl`, `tar`, `awk`, and `sha256sum` or `shasum`; it needs no Python, Bash, `jq`, `sudo`, or administrator access.

## Linux and macOS {#linux-macos}

Run the [public installer](/Kakoi/install.sh) with this one-liner to select the host architecture and, on Linux, GNU or musl libc. It resolves one stable release tag and pins every download to that tag. It verifies the published checksum manifest, package metadata and every extracted file before activation.

```sh
curl -fsSL https://saku0512.github.io/Kakoi/install.sh | sh
export PATH="$HOME/.local/bin:$PATH"
kakoi --version
kakoi doctor
```

The default installation is under `$HOME/.local/opt/kakoi/versions`; the managed launchers are in `$HOME/.local/bin`. Add that bin directory to your shell startup file if you want the command in future sessions. Set `KAKOI_INSTALL_PREFIX` to an absolute, user-owned directory before running the installer to use another prefix, then add its `bin` directory to PATH.

To inspect the script before running it or pin a published version, save it and install the exact tag:

```sh
curl -fsSL https://saku0512.github.io/Kakoi/install.sh -o install.sh
sh install.sh install v0.2.0
```

Repeat the one-liner to upgrade to the latest stable release. A failed or interrupted download leaves the previous active version in place. To switch back to a version that is still installed, or remove one:

```sh
sh install.sh rollback v0.2.0
sh install.sh uninstall v0.2.0
```

The uninstall command refuses modified or extra files within the managed package. For manual download and checksum inspection, use the matching archive, `.sha256`, dependency metadata, notice and SBOM from **one** [release](https://github.com/Saku0512/Kakoi/releases); see the [native archive guide](https://github.com/Saku0512/Kakoi/blob/release/v0.3.0/docs/native_distribution.md).

## Windows x86-64 MSI (compiler v0.3.0) {#windows-msi}

When the v0.3.0 release page lists the assets, download `kakoi-0.3.0+gREVISION-x86_64-pc-windows-msvc.msi` and its matching `.msi.sha256` file from that **same release** into an otherwise empty directory. Check the MSI before opening it in PowerShell:

```powershell
$msis = @(Get-ChildItem -LiteralPath . -Filter 'kakoi-*-x86_64-pc-windows-msvc.msi')
if ($msis.Count -ne 1) { throw 'Expected exactly one Kakoi MSI' }
$msi = $msis[0]
$line = (Get-Content -LiteralPath ($msi.FullName + '.sha256') -Raw).Trim()
$fields = $line -split '  ', 2
if ($fields.Count -ne 2 -or $fields[1] -ne $msi.Name) { throw 'Wrong MSI checksum file' }
$actual = (Get-FileHash -LiteralPath $msi.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
if ($actual -ne $fields[0]) { throw 'MSI checksum mismatch' }
```

Double-click the checked MSI. It installs for the current user under `%LOCALAPPDATA%\Saku0512\Kakoi` by default; choose another directory or the optional user PATH feature in the installer. Use Windows **Installed apps** to remove it. A newer MSI upgrades the previous version; rollback to an older version requires uninstalling the newer one first. The MSI needs no Python. It is currently **unsigned**, so Windows may show an unknown-publisher or SmartScreen warning. A checksum or GitHub attestation is not an Authenticode signature. Inspect the source release before deciding whether to run an unsigned installer.
