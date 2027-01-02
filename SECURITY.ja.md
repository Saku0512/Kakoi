# Kakoi セキュリティポリシー

[English](SECURITY.md)

**[脆弱性を非公開で報告する](https://github.com/Saku0512/Kakoi/security/advisories/new)**。機密情報を公開の Issue、プルリクエスト、ディスカッション、CI ログに載せないでください。

## サポート対象のバージョン

コンパイラ v0.4.0 は Linux、macOS、Windows の7種類の対象向けに公開済みです。コンパイラ v0.5.0 は、タグと一式の配布物が公開されるまでリリース候補版です。`main`、`release/v0.5.0`、候補版の配布物に関する報告も受け付けます。開発版を正確に特定するため、コミットもお知らせください。

セキュリティ修正の対象は、プレリリースを除く公開済みコンパイラの最新パッチ版です。旧パッチ版への修正の移植は保証しません。[言語仕様 v0.3.0](docs/language-specification.md) は別にバージョンを管理しています。仕様のタグや CI の成果物はコンパイラの正式リリースには含まれません。

## 脆弱性の報告方法

GitHub にログインして冒頭の非公開報告リンクを開くか、**Saku0512/Kakoi** の **Security and quality → Advisories → Report a vulnerability** を選んでください。フォームを開けない場合も、詳細は非公開のままにしてください。公開の場で尋ねる内容は、管理者への非公開の連絡方法に限ってください。

安定して再現しない場合も、分かる範囲で次の情報をお知らせください。

- 影響を受けるコンポーネント、コンパイラのバージョンまたはコミット、該当する場合は配布元とアーカイブのハッシュ値
- 影響、発生条件、期待した結果と実際の挙動
- OS、アーキテクチャ、ツールのバージョン、オプション、最小限の再現手順または入力例。例やログから認証情報、個人情報、無関係なソースコードを取り除いてください。

## 脆弱性情報の調整と公開

リポジトリ所有者の Saku0512 が GitHub の通知と非公開アドバイザリの一覧を確認し、非公開で受領を連絡して対応を主導します。再現性、影響、対象バージョンを調べ、判断の理由を説明し、報告者と緩和策を検討します。回答期限は定めていません。

調査中の議論と修正は非公開で進めます。アドバイザリと非公開フォークに招待するのは、調査、修正、レビューに必要な人に限ります。回帰テスト、修正または回避策、公開時期、クレジット表記を報告者と調整します。対象バージョン、影響、緩和策、修正版がある場合はそのバージョンをセキュリティアドバイザリで公表します。公開済みの配布物は保持し、修正は新しいバージョンで提供します。

## コンパイラのセキュリティモデル

型安全性の証明は [形式モデル](docs/type-safety.md) を対象とします。ソースコードからネイティブプログラムの実行に至るまで、段階ごとに異なる根拠が必要です。

| 対象 | 根拠と限界 |
| --- | --- |
| 言語仕様 | [検査を通過したモジュール](docs/type-safety.md#checking-function-modules) について、モデルは任意の有限スケジュールで機械の不変条件を維持し、`Stuck` に陥りません。診断は定義された結果の一つです。停止性は保証しません。 |
| Coq モデル | 型検査器の健全性や有限スケジュールに関する定理は、各定理の前提と Coq カーネルに依存します。仮定の監査と `coqchk` は形式化された証明を検査しますが、定理が明示的に要求する前提の成立までは示しません。一部のソース判定は字句解析や詳細化の処理を検査器と共有しており、仕様全体との独立した対応の証明は未完です。[証明の範囲](docs/type-safety.md#proof-boundaries) を参照してください。 |
| Rust コンパイラ | テストと [Rust・Coq の比較](docs/release.md#shared-checker-evidence) で確認するのは選定した入力です。全入力での等価性は未証明です。 |
| LLVM バックエンド | IR 検証とネイティブ出力のテストで変換と最適化を検査します。LLVM とシステムリンカを経たコード生成の正当性は未証明です。 |
| ランタイム | 静的リンクするランタイムがアリーナで値を管理します。[Rust の境界のレビュー記録](docs/unsafe-boundaries.md)に内部 ABI の条件と、メモリ操作・出力・異常時のテストをまとめています。内部 ABI をまたぐメモリ安全性とネイティブ実行の正当性は未証明です。 |
| 配布物 | チェックサムと SPDX SBOM はアーカイブをハッシュ値と依存関係一覧に結び付けます。GitHub の証明書はワークフローとソースのコミットを検証します。実行ファイルが仕様に従うことまでは証明しません。 |

## 信頼境界

ソースファイル、ビルドスクリプト、実行ファイルは個別に扱ってください。コンパイラ、対応するランタイム、LLVM ツール、リンカ、システムライブラリの入手元を確認してください。ネイティブツールを起動する前に `PATH`、`KAKOI_LLVM_BIN`、`CC`、`KAKOI_RUNTIME` を確認し、コンパイラとランタイムは同じビルドのものを使ってください。

## サプライチェーンの管理

[CI の方針](docs/ci-security.md) は依存関係の固定、`cargo-deny`、Action のコミット固定、ジョブごとの権限を扱います。[リリース管理](docs/release.md#github-release-controls) では検査の通過と公開前の手動承認が必要です。Dependabot によるバージョン更新と定期的なアドバイザリ検査は、それぞれの設定が `main` に反映されてから始まります。PR の検査に合格しても、定期実行の確認にはなりません。[リリース手順](docs/release.md#sbom-coverage) に SBOM の範囲とオブジェクト単位の対応付けの限界を記載しています。

## リリースの検証

v0.4.0 以降の7対象向けリリースは、[ネイティブリリースの検証手順](docs/release.md#verify-a-native-release) に従ってください。以下のコマンドは、単一アーカイブ形式だった v0.1.0 にのみ適用します。

**Saku0512/Kakoi** の [GitHub Releases](https://github.com/Saku0512/Kakoi/releases) で対象のコンパイラのタグを選び、タグが指すコミットと添付の `candidate.json` の `revision` を照合してください。`v0.1.0` では `compiler` が `0.1.0`、`target` が `x86_64-unknown-linux-gnu` であることも確認します。欠落や相違があれば作業を止めてください。

v0.1.0 では、同じリリースから次のアーカイブとチェックサムをダウンロードしてください。展開前にダウンロード先で `sha256sum` と `cmp` を使い、次のブロックをまとめて実行します。

```sh
(
    actual=$(sha256sum kakoi-0.1.0-x86_64-unknown-linux-gnu.tar.gz) || exit 1
    printf '%s\n' "$actual" | cmp - kakoi-0.1.0-x86_64-unknown-linux-gnu.tar.sha256 || exit 1
    echo "Checksum OK"
)
```

コマンドが成功し、`Checksum OK` と表示された場合だけ先に進んでください。この手順ではファイル名を含むチェックサムの記録全体を比較します。同じリリースから `sbom.spdx.json` と `candidate.json` も取得してください。リリースタグのコミットと `revision` を自分で照合した上で、新しい GitHub CLI と Python 3 を使い、ダウンロード先で次を実行します。署名された来歴と同一内容の SPDX 証明を検査します。

```sh
(
    set -e
    sha=$(python3 -c 'import json; print(json.load(open("candidate.json"))["revision"])')
    archive=kakoi-0.1.0-x86_64-unknown-linux-gnu.tar.gz
    gh attestation verify "$archive" --repo Saku0512/Kakoi --signer-workflow Saku0512/Kakoi/.github/workflows/candidate.yml --source-ref refs/heads/main --source-digest "$sha" --predicate-type https://slsa.dev/provenance/v1 --format json > archive.provenance.json
    gh attestation verify sbom.spdx.json --repo Saku0512/Kakoi --signer-workflow Saku0512/Kakoi/.github/workflows/candidate.yml --source-ref refs/heads/main --source-digest "$sha" --predicate-type https://slsa.dev/provenance/v1 --format json > sbom.provenance.json
    gh attestation verify "$archive" --repo Saku0512/Kakoi --signer-workflow Saku0512/Kakoi/.github/workflows/candidate.yml --source-ref refs/heads/main --source-digest "$sha" --predicate-type https://spdx.dev/Document/v2.3 --format json > archive.sbom.json
    python3 - <<'PY'
import hashlib, json
from pathlib import Path
archive = Path('kakoi-0.1.0-x86_64-unknown-linux-gnu.tar.gz')
sbom = json.loads(Path('sbom.spdx.json').read_text())
digest = hashlib.sha256(archive.read_bytes()).hexdigest()
root, = [p for p in sbom['packages'] if p['SPDXID'] == 'SPDXRef-Distribution']
if root['packageFileName'] != archive.name:
    raise SystemExit('SBOM archive name differs')
if {'algorithm': 'SHA256', 'checksumValue': digest} not in root['checksums']:
    raise SystemExit('SBOM archive hash differs')
if not any(item['verificationResult']['statement']['predicate'] == sbom
           for item in json.loads(Path('archive.sbom.json').read_text())):
    raise SystemExit('Attested SBOM differs')
print('Provenance and SBOM OK')
PY
)
```

CLI の3回の呼び出しがすべて成功する必要があります。証明の欠落、ファイルの改変、別の署名ワークフローや別のソースコミットは検証を失敗させます。署名は認められたワークフローでの配布物の出所を示しますが、コンパイラの正当性や SBOM に記載した範囲の完全性までは保証しません。

[v0.1.0 のインストール手順](docs/install-v0.1.0.md) に従い、新しいディレクトリに展開してください。手順では検査用に `prefix` を設定し、`KAKOI_RUNTIME` を解除します。`PATH` を変更する前に `"$prefix/bin/kakoi" doctor` が成功し、`"$prefix/bin/kakoi" run "$prefix/examples/clock.koi"` が `Saku 0` と出力することを確認します。これにより、旧版が既に存在する場合も今回インストールしたコンパイラを検査できます。

## セキュリティ上の制約

[実装範囲と処理量の上限](docs/KNOWN_LIMITS.md) により検査を完了できない場合があります。資源上限への到達からソースの妥当性は判断できません。Kakoi にサンドボックス機能はありません。`kakoi run` と `kakoi run --interpret` はどちらもプログラムを実行します。信頼できない入力やプログラムはコンパイル時から機密情報やホストの書き込み可能なファイルから隔離し、ネットワークアクセス、CPU、メモリ、出力量を制限してください。
