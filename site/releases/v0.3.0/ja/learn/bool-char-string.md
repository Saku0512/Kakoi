# bool・char・string

## 学習目標 {#learning-objective}

Unicode スカラー数、UTF-8 バイト数、利用者が目で認識する文字を混同せず、論理値と Unicode テキストを扱えるようにします。

## 論理値 {#bool}

`bool` が含むのは `true` と `false` だけです。条件には論理値が必要で、数値や文字列を truthy として扱いません。`!`、`&&`、`||` は論理値に作用し、後の2つは短絡評価します。比較と所属判定も `bool` を生成します。

## Unicode スカラー文字 {#char}

`char` は Unicode スカラー値1個を含みます。リテラルは単引用符を使い、`\n` や `\u{6d77}` などのエスケープを使えます。文字の範囲はスカラー順で、サロゲート符号位置を飛ばします。ロケールの照合順、大文字小文字の変換、正規化は行いません。

## 文字列と測り方 {#string}

`string` は Unicode スカラー値の有限列です。文字列リテラルは二重引用符を使います。`len` はスカラー数、`bytes` は UTF-8 エンコードのバイト数を数えます。条件には、許される `chars`、有界な `pattern`、`prefix`、`suffix`、`contains`、辞書順の範囲、適用可能な一意性や整列も指定できます。

```kakoi
type Initial is char['A'..'Z'];
type Label is string[len: 1..8, prefix: "K"];

fn main() {
    let initial: Initial = 'K';
    let label: Label = "Kakoi";
    print(true, initial, label);
}
```

引用リテラルでは引用符、バックスラッシュ、`\n`、`\r`、`\t`、`\u{hex}` をエスケープできます。デコードした文字リテラルは正確に1スカラーでなければなりません。文字列や文字は自動的に正規化されません。

## 添字と境界 {#indexing}

文字列の添字は0始まりの Unicode スカラー位置で、UTF-8 のバイト位置ではありません。`0 <= i < len` のとき有効です。静的に不可能な添字は拒否され、安全性を証明できない値は実行時に検査されます。

## よくある間違い {#common-mistake}

`len` と `bytes` が等しいとは考えないでください。`"海"` のスカラー長は1で UTF-8 では3バイト、絵文字は1スカラーでも4バイトになることがあります。

## 練習 {#exercise}

`id-` で始まり、正確に8スカラー、UTF-8 で 8〜10 バイトの文字列型を宣言します。`"id-海.koi"` と `"id-🐚.koi"` を、代入前に所属判定で試してください。

## リファレンス {#reference}

規範的な[型と制約](/Kakoi/ja/reference/language/#types-and-constraints)の要約と文法を参照してください。

## 次の章 {#next}

[予約チュートリアル](/Kakoi/ja/learn/reservation/)で考え方を応用します。続く Book パートでは、集約と制約の規則を詳しく扱います。
