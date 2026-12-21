<p align="center">
  <img src="assets/kakoi.svg" width="128" height="128" alt="Kakoi">
</p>

# Kakoi

[English](README.md) · 日本語 · [言語仕様書（英語・草案 0.2）](docs/language-specification.md)

Kakoi（カコイ）は、設計中の静的型付けプログラミング言語です。型ごとに、値が満たすべき条件と、計算結果がその範囲を外れたときの振る舞いを定義できます。

## 構文案

ソースファイルの拡張子は `.koi` です。次の例では、23時から1時間進めたときの動作を、変数 `hour` の型で定めています。

```text
type Hour = int[0..23] => wrap;
type Name = string[len: 1..16];

fn main() {
    let name: Name = "Saku";
    var hour: Hour = 23;
    hour += 1;
    print(name, hour);  // Saku 0
}
```

`Hour` には `=> wrap` を指定しているため、23 に 1 を足して代入すると 0 に戻ります。`Name` には、Unicode スカラー値を1〜16個含む文字列を指定できます。

Kakoi では、制約違反をできる限りコンパイル時に検出することを目指しています。実行時の入力によって制約を満たすかどうかが変わる場合は、コード上で明示的に検査します。

## Coq での検証

[この例の形式証明](proofs/SpecProgram.v)では、入力が仕様書の原文とバイト単位で一致することを確認し、型安全性と、正常終了までに `"Saku"` と `0` を1行分出力することを証明しています。Coq 8.20.1 と Python 3.9 以降を用意し、`sh proofs/check.sh` で再検証できます。[検査器が対応する構文](docs/type-safety.md#from-utf-8-to-mixed-scalar-bindings)で書いたファイルも、`sh proofs/check.sh path/to/program.koi` で検証できます。

## 開発状況

[言語仕様書（英語）](docs/language-specification.md) に、設計中の規則とコード例をまとめています。コンパイラはまだリリースしていません。

[型安全性の形式証明（英語）](docs/type-safety.md) では、草案 0.2 の一部を表す構文木について、再帰呼び出し、変数の保存値、書き込み回数、有効期限を含む型安全性を Coq で証明しています。[複数のスカラー変数を扱うプログラム](proofs/Bindings.v)と[整数区間型のプログラム](proofs/SourceFiles.v)では、構文を限定して UTF-8 のソースから実行までを検証しています。[binary64 の表現と丸め](proofs/Binary64.v)も検証対象です。[攻撃ダメージの計算例](proofs/Showcase.v) も検証済みです。全ソースプログラムを対象とする証明は未完了です。

プロジェクトの標準言語は英語です。日本語版の README に加えて、今後はコンパイラの診断メッセージも日本語で表示できるようにする予定です。

<p align="center">
  <img src="assets/mascot.png" width="200" height="200" alt="Kakoiのマスコットのヤドカリ">
</p>
