# 制約

## 学習目標 {#learning-objective}

区間構文を正確に読み、有限な選択肢と構造条件を組み合わせ、所属判定が後の書き込みに根拠を与える条件を理解します。

## 閉区間・開区間・刻み付き区間 {#ranges}

`[a..b]` は両端を含みます。丸括弧は端点を除外し、`(a..b]`、`[a..b)`、`(a..b)` が開区間と半開区間です。境界を省くと `[..b]` または `[a..]` になります。正の `step N` は下限を基準に N ごとの値を選びます。

```text
int[1..6]                 // 1 から 6
int[0..10 step 2]         // 0, 2, 4, 6, 8, 10
float[0.0..1.0)           // 0.0 を含み 1.0 を除外
char['a'..'z']            // Unicode スカラー順
```

逆向きの境界は空集合です。固定幅の基底には元の上限と下限もあります。rational 区間は正確な rational 定数を使い、有界でも反復や抽選が可能な有限集合とは限りません。

## 点・選択肢・集合式 {#alternatives}

1つの制約リスト内の縦棒は選択肢です。例は `int[1 | 4..6 | 10]` です。型式の階層では `|` が和、`&` が積、`\` が差を表します。結果の領域は穴を保ち、必要な根拠がある場合だけ、異なる許容値から最小・最大・要素数を計算します。

## 文字列と配列の条件 {#structured-conditions}

文字列には `len`、UTF-8 の `bytes`、許される `chars`、有界な `pattern`、`prefix`、`suffix`、`contains`、辞書順範囲を指定できます。配列は `len`、`unique`、`sorted` を使い、要素型は不変のままです。1つのリストの条件はすべて成立する必要があり、制約構造を矛盾させるキーの重複は不正な宣言です。

```text
type FileId is string[
    len: 8,
    bytes: 8..10,
    prefix: "id-",
    suffix: ".koi"
];
type Hand is array<int[1..13]>[len: 5, unique: true, sorted: asc];
```

## 述語・所属判定・絞り込み {#predicates-and-membership}

`where` は、通常の基底と部品の検査後に純粋で停止可能な述語を追加します。暗黙の候補は `value` です。述語はレコードフィールド間の関係を表し、適格な検証ヘルパーを呼べますが、検証中に任意の副作用を起こしたり、停止証明なしに再帰したりはできません。

`candidate in T` という所属判定は元の候補を調べ、`T` のポリシーを実行しません。実行時の所属判定に成功すると true 側で変更していない値を絞り込み、strict な代入先への根拠にできます。式を再計算したり新しく抽選したりすると、その証拠は失われます。

次の完全な対応例は `4` を表示します。

```kakoi
type EvenDigit is int[0..9] where value % 2 == 0;

fn main() {
    let digit: EvenDigit = 4;
    print(digit);
}
```

```text
type EvenDigit is int[0..9] where value % 2 == 0;

fn keep(raw: int) -> EvenDigit {
    if (raw in EvenDigit) {
        return raw;
    }
    return 0;
}
```

## よくある間違い {#common-mistake}

`a..b` が常に有限だとは考えないでください。正確な rational 区間には無限個の値があり、不透明な述語があると有限に見える覆いでも個数を証明できないことがあります。

## 練習 {#exercise}

2と、6から30までの3の倍数を含み、18だけを除く整数領域を書いてください。続いて、変更していない入力をその型に保存する所属判定ガードを書きます。

## リファレンス {#reference}

規範的な[型と制約](/Kakoi/ja/reference/language/#types-and-constraints)、[静的検査](/Kakoi/ja/reference/language/#static-checking)、[集合とサンプリング](/Kakoi/ja/reference/language/#sets-and-sampling)の要約を参照してください。

## 次の章 {#next}

[境界動作](/Kakoi/ja/learn/boundary-behavior/)へ進み、候補が領域外にあるとき代入先が何をするか決めます。
