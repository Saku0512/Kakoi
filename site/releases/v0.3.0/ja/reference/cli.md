# CLI コマンド

ソースからコンパイラを導入した後、リポジトリを取得したディレクトリで実行します。

## 環境を確認する {#check-setup}

`kakoi doctor` は LLVM とリンカを確認します。`kakoi --version` が示すのはコンパイラのバージョンであり、言語のエディションではありません。

## 検査して実行する {#check-run}

```sh
kakoi check examples/clock.koi
kakoi run examples/clock.koi --interpret
kakoi run examples/clock.koi -O0
```

`--interpret` は型付き IR のインタプリタ、`-O0` はネイティブ実行を使います。すべてのオプションは[コンパイラのガイド](https://github.com/Saku0512/Kakoi/blob/release/v0.3.0/docs/compiler.md)を参照してください。

## 実行ファイルを作る {#build}

```sh
kakoi build examples/clock.koi -o clock
./clock
```
