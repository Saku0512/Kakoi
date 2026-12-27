# はじめに {#first-program}

## 学習目標 {#learning-objective}

完全な Kakoi ソースファイルの形を確認し、実行せずに検査し、インタープリタ実行とネイティブ実行を比較できるようにします。

## コンパイラを準備する {#prepare-compiler}

[インストールガイド](/Kakoi/ja/setup/)に従ってください。`examples/clock.koi` を使えるようにリポジトリのルートで作業し、`kakoi --version` で選択中のビルドを確認します。

Kakoi ソースは UTF-8 で、拡張子は `.koi` です。1ファイルが1モジュールになります。実行可能なモジュールには、引数がなく結果が `void` の `fn main()` が正確に1つ必要です。`->` を省略すると結果は自動的に `void` になります。

## ソース {#source}

```kakoi
type Hour is int[0..23] => wrap;
type Name is string[len: 1..16];

fn main() {
    let name: Name = "Saku";
    var hour: Hour = 23;
    hour += 1;
    print(name, hour);
}
```

`type` 宣言には `is` を使います。文の末尾にはセミコロンが必要です。関数本体は波括弧で囲み、後ろにセミコロンを付けません。`print` は引数を空白で区切って書き出し、最後に改行します。

## 検査と実行 {#check-and-run}

```sh
kakoi check examples/clock.koi
kakoi run examples/clock.koi --interpret
kakoi run examples/clock.koi -O0
```

`check` はモジュール全体を構文解析・名前解決・検証し、実行はしません。`--interpret` は検査済みプログラムをインタープリタで実行します。`-O0` はネイティブ実行ファイルをビルドして実行し、`-O1` から `-O3` はより高いネイティブ最適化レベルです。どちらの実行経路も同じ観測可能な動作を保つ必要があります。

## 実行結果 {#expected-result}

検査に成功すると何も表示しません。どちらの実行でも `Saku 0` が表示されます。加算結果は 24 で、`hour` への書き込み時に `Hour` のポリシーが適用され、0 に折り返します。

## よくある間違い {#common-mistake}

改行が終端に見えてもセミコロンを省略しないでください。Kakoi にセミコロンの自動挿入はなく、直後が `}` でも必要です。

## 練習 {#exercise}

最初の時刻を 22 に変え、両方の実行結果を予想します。続いて `kakoi fmt --check examples/clock.koi` を実行してください。整形済みなら終了コード0で何も表示しません。

## リファレンス {#reference}

規範的な[プログラムと式](/Kakoi/ja/reference/language/#programs-and-expressions)の要約と文法を参照してください。

## 次の章 {#next}

[束縛と値](/Kakoi/ja/learn/bindings-and-values/)へ進み、`let`、`var`、注釈、推論、名前上の同一性を理解します。
