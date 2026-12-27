# 束縛と値

## 学習目標 {#learning-objective}

`let` と `var` を使い分け、注釈と推論を理解し、値の名前上の同一性と内部表現を分けて扱えるようにします。

## 不変・可変の束縛 {#let-and-var}

`let` は不変の束縛を作り、`var` は再代入を許します。どちらにも初期値が必要です。引数とループ変数は不変です。ブロックは字句スコープを作り、束縛は初期化式の後から見えるようになります。

```kakoi
type UserId is int[1..9999];

fn main() {
    let id: UserId = 7;
    var attempts: int[0..3] = 0;
    attempts += 1;
    print(base(id), attempts);
}
```

## 注釈と推論 {#annotations-and-inference}

注釈は `var attempts: int[0..3]` のように宣言上の代入先を固定します。注釈がなければ初期値が型を与えます。名前付きの初期値は名前を保ちます。名前のない `let` は推論した型を保ち、注釈のない `var` は内部型の後続値を受け取れる範囲まで広がります。

宣言型は今後許される書き込みを決めます。フロー型は、ある地点で現在あり得る値を記録します。ガードはフロー上の事実を狭め、成功した代入は事実を置き換えますが、宣言型を暗黙に変えることはありません。

## 名前上の同一性と `base` {#nominal-identity}

各 `type` 宣言は別個の名前付き型を作ります。同じ `int[0..100]` を基にした2つの宣言も別の概念です。`Destination(base(source))` で意図的に変換します。`base` が取り除くのは外側の名前だけで、入れ子の同一性や寿命制限は消しません。

## よくある間違い {#common-mistake}

範囲が等しいからといって名前付きの値を交換可能だと考えないでください。どちらも 0 から 100 を許しても、`Battery` は明示的な同一性の変更なしに `HP` へ入りません。

## 練習 {#exercise}

`UserId` と並べて `type AccountId is int[1..9999];` を宣言します。`UserId` を直接代入してから、`AccountId(base(id))` で修正してください。

## リファレンス {#reference}

[プログラムと式](/Kakoi/ja/reference/language/#programs-and-expressions)と[型と制約](/Kakoi/ja/reference/language/#types-and-constraints)を参照してください。

## 次の章 {#next}

[型の全体像](/Kakoi/ja/learn/types/)へ進み、v0.3.0 のすべてのプリミティブ型と集約型を確認します。
