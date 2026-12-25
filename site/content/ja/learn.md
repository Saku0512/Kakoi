# Kakoi を学ぶ

型によって午前0時の動きを決めるプログラムから始めます。以下はリポジトリのソース導入手順とサンプルを使います。未公開のインストーラーは必要ありません。

## コンパイラを準備する

[ソースからの導入手順](https://github.com/Saku0512/Kakoi/blob/release/v0.3.0/docs/compiler.md#install-from-source)に Rust、LLVM、リンカの前提条件があります。このリポジトリを取得したディレクトリで実行します。

```sh
sh scripts/install.sh
export PATH="$HOME/.local/bin:$PATH"
kakoi doctor
```

最新の安定版を入れるスクリプトと Windows MSI はコンパイラ v0.3.0 の計画です。公開までは[リリース一覧](https://github.com/Saku0512/Kakoi/releases)から利用できる配布物を選んでください。

## 次に進む

章一覧の **最初のプログラム** で時計の検査と実行を試せます。詳しい説明は[日本語の入門ガイド](https://github.com/Saku0512/Kakoi/blob/release/v0.3.0/docs/guide.ja.md)にあります。
