# Kakoi を学ぶ

型によって午前0時の動きを決めるプログラムから始めます。

## コンパイラを準備する

Linux・macOS では[公開インストーラー](/Kakoi/install.sh)から公開済みの最新安定版を導入できます。

```sh
curl -fsSL https://saku0512.github.io/Kakoi/install.sh | sh
export PATH="$HOME/.local/bin:$PATH"
kakoi doctor
```

ホストのアーキテクチャと Linux の libc を自動判定します。コンパイラには引き続き LLVM 19 とネイティブリンカが必要で、`kakoi doctor` で確認できます。特定リリースの固定、ロールバック、削除、導入先の変更は[ネイティブ導入ガイド](https://github.com/Saku0512/Kakoi/blob/release/v0.3.0/docs/native_distribution.md#public-linux-and-macos-installer)を参照してください。ソースからビルドする場合は[導入手順](https://github.com/Saku0512/Kakoi/blob/release/v0.3.0/docs/compiler.md#install-from-source)を参照してください。Windows MSI はコンパイラ v0.3.0 で予定しています。

## 次に進む

章一覧の **最初のプログラム** で時計の検査と実行を試せます。詳しい説明は[日本語の入門ガイド](https://github.com/Saku0512/Kakoi/blob/release/v0.3.0/docs/guide.ja.md)にあります。
