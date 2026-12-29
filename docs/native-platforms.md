# v0.4.0 native platform qualification

[日本語](#日本語) · [Archive installation and checksums](native_distribution.md)

The seven targets below are for the v0.4.0 release candidate. Use the [v0.3.0 distribution guide](https://github.com/Saku0512/Kakoi/blob/v0.3.0/docs/native_distribution.md)
for the latest published compiler. The candidate workflow qualifies native
builds for their own OS, CPU and ABI. Cross-compilation, 32-bit systems,
Windows ARM64 and MinGW are outside this matrix. Choose GNU for glibc systems
and musl for Alpine. The two Linux ABIs are not interchangeable.

The [candidate workflow](../.github/workflows/candidate.yml) runs the
[native matrix](../.github/workflows/portability.yml) alongside candidate
verification. Only a recognized prose-only change can skip the matrix.
Manual dispatch always runs full validation. The required `verify` job
checks both results and the revision from all seven installed tests before
publication can proceed. The [release workflow](release.md#publication) checks
the exact transferred bytes against each installed test before signing. Qualification alone does not publish v0.4.0.

Every host runs workspace tests and exercises the tools from a source build,
then extracts a fresh candidate, installs it under a Unicode path with spaces,
removes the extracted tree and tests the installed commands. Each job compares
interpreter and native execution at `-O0` through `-O3`, checks the clock
executable at each level, replays battle with seed 2026, verifies JSON errors
and a runtime failure with seed 1, and rejects a mismatched architecture in
the installer manifest. The job log includes the archive digest, revision,
fixture source, argument lists, REPL input and expected exit statuses for reproduction.

The installed test also builds a standalone executable at each optimization
level. With `KAKOI_TEST_RANKS=8,3,1` the interpreter and all four binaries
print `start`, then a line containing `海`, a NUL byte and `x 4 6 true`.
With only rank `8`, the second recursive call fails with `ChoiceExhausted`
and exit status 1. Only the completed `start` line reaches stdout. The log
records the source and test-only ranks for replay. Leave this variable unset
for normal use.

The installed driver also checks a function without `main` using
`check --declarations` and `fmt --declarations`. Formatting twice must preserve
the comment and produce identical bytes. The REPL must return `42` for
`twice(21)` before and after formatting, and keep the definition after a
rejected submission. Ordinary check, build and run must report `InvalidEntry`
for the fragment. A wrong argument count after a UTF-8 comment tests
`WrongArity` byte offsets in English, Japanese and JSON, rejection without
rewriting the source, and the offline `explain` command.

| Native target | CI host baseline | C linker driver | Runtime archive |
| --- | --- | --- | --- |
| `x86_64-unknown-linux-gnu` | Debian 13 on Ubuntu 24.04 x86-64 | `cc` (GCC and glibc development files) | `libkakoi_runtime.a` |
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
(`opt` and `llc`), a native C linker and Python 3.11 or later for archive tests. Build both the
compiler and runtime from the same checkout on the target host:

```sh
cargo build --locked --workspace --release
python3 -B tests/platform_smoke.py target/release
python3 -B tests/native_distribution.py target/release
```

On Windows, replace `python3` with `python` in a shell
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

## Candidate archives and platform warnings

Use `kakoi-VERSION+gREVISION-TRIPLE.tar.gz` on Unix or
`kakoi-VERSION+gREVISION-x86_64-pc-windows-msvc.zip` on Windows.
REVISION is the first 12 hexadecimal digits of the source commit. Follow the
[installation guide](native_distribution.md) to verify and install the
matching archive. With its `bin` directory on PATH, run `kakoi doctor` and
`kakoi run PATH_TO_INSTALL/examples/battle.koi --seed 2026 -O3`.
The last line should be `Survived`.

The build provides no Developer ID signing, Apple notarization or Windows
Authenticode signing. Gatekeeper or SmartScreen may warn or block execution.
CI tests locally built archives and does not simulate downloaded-file
quarantine or establish publisher identity.

## 日本語

v0.4.0 候補版は、ビルドに使う OS・CPU・ABI と実行環境が一致する場合に対応します。
クロスコンパイル、32 ビット、Windows ARM64、MinGW は対象外です。
Linux は glibc 環境で GNU 版、Alpine では musl 版を使います。
以下は CI の検証環境です。対応する最小 OS バージョンは未確定です。

| ターゲット | CI 環境 | リンクに必要なツール |
| --- | --- | --- |
| `x86_64-unknown-linux-gnu` | Ubuntu 24.04 x86-64 上の Debian 13 | GCC、binutils、glibc 開発用ファイル |
| `aarch64-unknown-linux-gnu` | Ubuntu 24.04 ARM64 上の Debian 13 | GCC、binutils、glibc 開発用ファイル |
| `x86_64-unknown-linux-musl` | Ubuntu 24.04 x86-64 上の Alpine 3.23 | GCC、binutils、musl 開発用ファイル |
| `aarch64-unknown-linux-musl` | Ubuntu 24.04 ARM64 上の Alpine 3.23 | GCC、binutils、musl 開発用ファイル |
| `x86_64-apple-darwin` | macos-15-intel | Xcode Command Line Tools の clang、macOS SDK |
| `aarch64-apple-darwin` | macos-15（Apple シリコン） | Xcode Command Line Tools の clang、macOS SDK |
| `x86_64-pc-windows-msvc` | windows-2025 | LLVM 19 の clang.exe、MSVC、Windows SDK |

全環境で LLVM 19.1.7 の `opt` と `llc` が必要です。ソースビルドには Rust 1.85 以上、
アーカイブのインストールと削除には Python 3.11 以上を使います。CI ログには各環境の
リンカー、SDK または libc の実測バージョンを記録します。

配布候補の名前は `kakoi-VERSION+gREVISION-TRIPLE` に Linux・macOS では
`.tar.gz`、Windows では `.zip` を付けます。REVISION はコミット SHA の先頭 12 桁です。
[インストール手順](native_distribution.md)に従って SHA-256 を照合し、展開後に次を実行します。
Unix では展開先で、Windows では展開先の PowerShell で実行してください。

```sh
prefix="$HOME/kakoi-test"
python3 install.py install --prefix "$prefix" &&
  "$prefix/bin/kakoi" doctor &&
  "$prefix/bin/kakoi" run "$prefix/examples/battle.koi" --seed 2026 -O3
```

```powershell
$prefix = Join-Path $HOME 'kakoi-test'
python install.py install --prefix $prefix
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
& "$prefix/bin/kakoi.exe" doctor
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
& "$prefix/bin/kakoi.exe" run "$prefix/examples/battle.koi" --seed 2026 -O3
```

最後の行は `Survived` です。CI は展開元を削除してから、インタプリタと
`-O0`〜`-O3` の出力、診断、終了コードを確認します。

再帰呼び出しのテストでは、各最適化レベルでビルドした実行ファイルを直接起動します。
テスト専用の `KAKOI_TEST_RANKS=8,3,1` を指定すると、インタプリタと 4 本の実行ファイルは
1 行目に `start`、2 行目に `海`、NUL バイト、`x 4 6 true` を順に出力します。
`8` だけを指定すると、2 回目の `pick` の再帰中に `ChoiceExhausted` で終了します。
終了コードは 1 で、標準出力には `start` の行だけが残ります。再現用のソースと抽選列は
ログに記録します。通常の実行ではこの環境変数を設定しないでください。

全環境でインストール済みの `check --declarations` と `fmt --declarations` を使い、
`main` のない関数を検査します。コメントが残り、2 回整形しても結果が同じで、
整形前後とも REPL で `twice(21)` が `42` になることを確認します。誤った入力を
拒否した後も関数定義は残ります。通常の検査・ビルド・実行では `InvalidEntry` が
必要です。日本語のコメントに続く引数の個数エラーでは、英語・日本語・JSON の
`WrongArity` のバイト位置、整形失敗時の原文保持、オフラインの `explain` を検証します。
再現用の REPL 入力もログに記録します。

開発版には Apple の Developer ID
署名・公証や Windows の Authenticode 署名がありません。Gatekeeper や SmartScreen が
警告を表示したり実行を止めたりする場合があります。CI はダウンロード時の隔離を再現しません。
