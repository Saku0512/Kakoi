# コンパイラリファレンス

このページは日本語の早見表です。内部 IR、ネイティブ生成、検査アルゴリズム、テスト契約を含む完全版は同じサイトの[英語版コンパイラリファレンス](/Kakoi/en/reference/compiler/)で確認できます。

## ソースから導入 {#install-from-source}

Rust 1.85 以降、LLVM 19.1.7、C リンカードライバーが必要です。

```sh
cargo build --release -p kakoi-cli
target/release/kakoi doctor
```

## 主なコマンド {#commands}

- `kakoi doctor` — ネイティブツールチェーンを検査します。
- `kakoi check FILE` — ソースを実行せず検査します。
- `kakoi run FILE --interpret` — 型付き IR インタープリターで実行します。
- `kakoi run FILE -O0` — ネイティブ経路で実行します。
- `kakoi build FILE -o OUTPUT` — 実行ファイルを生成します。
- `kakoi fmt FILE` — Kakoi ソースを整形します。
- `kakoi explain CODE` — 診断コードをオフラインで説明します。

## 結果と上限 {#results-and-limits}

終了コード 0 は成功、1 はソース拒否、2 は利用方法の誤り、3 は未対応コア、4 は資源上限による未完了、5 はドライバーまたは実行時の失敗です。正確な上限と診断順序は英語版完全リファレンスに掲載しています。
