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

## 開発状況

[言語仕様書（英語）](docs/language-specification.md) に、設計中の規則とコード例をまとめています。コンパイラはまだリリースしていません。

[型安全性の形式証明（英語）](docs/type-safety.md) では、草案 0.2 のうち、書き込み回数に制限のある整数の更新や、条件分岐で値を返す関数について、トークン列から実行までを Coq で検証しています。`family` の遷移、抽選構文、厳密な確率計算、集約値の権限にも個別の定理があります。言語全体の証明は未完了です。Coq 8.20.1 で `sh proofs/check.sh` を実行すると再検証できます。

プロジェクトの標準言語は英語です。日本語版の README に加えて、今後はコンパイラの診断メッセージも日本語で表示できるようにする予定です。

<p align="center">
  <img src="assets/mascot.png" width="200" height="200" alt="Kakoiのマスコットのヤドカリ">
</p>
