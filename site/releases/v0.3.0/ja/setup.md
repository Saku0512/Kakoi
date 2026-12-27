# Kakoi をインストールする

このガイドはコンパイラ v0.3.0 を対象にします。POSIX インストーラーは常に公開済みの最新安定版を選ぶため、v0.3.0 を使う場合は先に[リリース一覧](https://github.com/Saku0512/Kakoi/releases)へ v0.3.0 が掲載されていることを確認してください。v0.3.0 の配布物には後述の Windows MSI も含まれます。アーカイブ、インストーラー、メタデータは同じリリースのものだけを使います。

## 対応ホストと前提ツール {#prerequisites}

| ホスト | 選択される配布物 | ネイティブコンパイル用の外部ツール |
| --- | --- | --- |
| Linux x86-64、GNU libc | `x86_64-unknown-linux-gnu` | LLVM 19 の `opt`/`llc`、GCC、binutils、glibc ヘッダー |
| Linux ARM64、GNU libc | `aarch64-unknown-linux-gnu` | LLVM 19 の `opt`/`llc`、GCC、binutils、glibc ヘッダー |
| Linux x86-64、musl libc | `x86_64-unknown-linux-musl` | LLVM 19 の `opt`/`llc`、GCC、binutils、musl ヘッダー |
| Linux ARM64、musl libc | `aarch64-unknown-linux-musl` | LLVM 19 の `opt`/`llc`、GCC、binutils、musl ヘッダー |
| macOS Intel | `x86_64-apple-darwin` | LLVM 19 の `opt`/`llc`、Xcode Command Line Tools、macOS SDK |
| macOS Apple Silicon | `aarch64-apple-darwin` | LLVM 19 の `opt`/`llc`、Xcode Command Line Tools、macOS SDK |
| Windows x86-64 | `x86_64-pc-windows-msvc` | LLVM 19 の `opt.exe`/`llc.exe`/`clang.exe`、MSVC、Windows SDK |

上記のツールはホストごとに別途導入してください。インストーラーには含まれません。`kakoi doctor` でネイティブビルド環境を確認できます。Linux・macOS の導入には `curl`、`tar`、`awk`、`sha256sum` または `shasum` が必要です。Python、Bash、`jq`、`sudo`、管理者権限は不要です。

## Linux・macOS {#linux-macos}

[公開インストーラー](/Kakoi/install.sh)の one-liner はアーキテクチャと、Linux の場合は GNU/musl libc を判定します。最新の安定版タグを一度だけ決め、そのタグから配布物を取得します。公開チェックサム、配布物のメタデータ、展開後の全ファイルを検証してから有効化します。

```sh
curl -fsSL https://saku0512.github.io/Kakoi/install.sh | sh
export PATH="$HOME/.local/bin:$PATH"
kakoi --version
kakoi doctor
```

標準の導入先は `$HOME/.local/opt/kakoi/versions` で、管理対象の起動コマンドは `$HOME/.local/bin` に置かれます。次回以降のシェルでも使う場合は、その bin ディレクトリをシェルの起動設定で PATH に加えてください。別の場所へ導入する場合は、実行前に絶対パスの `KAKOI_INSTALL_PREFIX` を指定し、その `bin` ディレクトリを PATH に追加します。

実行前にスクリプトを確認する場合や公開済みのバージョンを固定する場合は、保存して正確なタグを指定します。

```sh
curl -fsSL https://saku0512.github.io/Kakoi/install.sh -o install.sh
sh install.sh install v0.2.0
```

最新安定版への更新は one-liner を再実行します。取得の失敗や中断では、以前の有効なバージョンが保持されます。導入済みの旧版へ切り替えるか、指定した版を削除する場合は次を使います。

```sh
sh install.sh rollback v0.2.0
sh install.sh uninstall v0.2.0
```

削除時に管理対象の配布ディレクトリへ変更・追加したファイルがあると削除を拒否します。手動取得とチェックサム確認には、**同じ**[リリース](https://github.com/Saku0512/Kakoi/releases)のアーカイブ、`.sha256`、依存関係メタデータ、notice、SBOM を使ってください。[ネイティブ配布ガイド](https://github.com/Saku0512/Kakoi/blob/release/v0.3.0/docs/native_distribution.md)に手順があります。

## Windows x86-64 MSI（コンパイラ v0.3.0） {#windows-msi}

v0.3.0 のリリースページに配布物が掲載されたら、**同じリリース**から `kakoi-0.3.0+gREVISION-x86_64-pc-windows-msvc.msi` と対応する `.msi.sha256` を空のディレクトリへ保存します。開く前に PowerShell で MSI を検証します。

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

検証した MSI をダブルクリックします。標準では現在のユーザーの `%LOCALAPPDATA%\Saku0512\Kakoi` へ導入され、画面で別の導入先やユーザー PATH の追加を選べます。削除は Windows の **インストールされているアプリ** から行います。新しい MSI は旧版を更新します。旧版へ戻すには新しい版を先にアンインストールする必要があります。MSI に Python は不要です。現時点では**コード署名がない**ため、発行元不明や SmartScreen の警告が表示される場合があります。チェックサムや GitHub の attestation は Authenticode 署名ではありません。実行するか判断する前に配布元のリリースを確認してください。
