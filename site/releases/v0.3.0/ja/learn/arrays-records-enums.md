# 配列・レコード・列挙

## 学習目標 {#learning-objective}

各部品の正確な型を保ちながら、順序付きコレクション、固定レコード、閉じた選択肢をモデル化します。

## 配列とリテラル推論 {#arrays}

`array<T>` は `T` の有限な順序付き列です。配列リテラルは `[a, b]`、添字は0始まりです。`array<int>` のような代入先は要素型を与え、`[]` にも文脈を与えます。代入先がなければ、リテラル推論は各要素を確定する前に共通要素型を1つ選びます。そのため空のリテラルには文脈が必要です。

配列の制約には、スカラー数の `len`、要素の `unique`、`sorted: asc|desc`、外側の集合・述語規則があります。長さは要素数です。下の検証済み例は基本的な配列を実行します。高度な制約と操作の正確な境界はコンパイラリファレンスで確認してください。

```text
let values = [1, 2, 3];
let empty: array<int> = [];
type Pair is array<int>[len: 2];
type OrderedNames is array<string>[len: 1..8, unique: true, sorted: asc];
```

次の完全な例はドキュメント検証器が対応するコンパイラで検査し、`[1, 2]` を表示します。

```kakoi
type Pair is array<int>[len: 2];

fn main() {
    let pair: Pair = [1, 2];
    print(pair);
}
```

## 部品型の不変性 {#component-invariance}

部品型の不変性とは、完成した配列が別の代入先へ入るには要素型が構造的に同一でなければならないという規則です。現在の値についてのフロー上の事実は、その型を変えません。全整数が範囲内でも `array<int>` は `array<Hour>` にはなりません。`Hour` の代入先で再構築し、各要素を実際に書き込みます。

リテラル推論は、全要素に共通する名前上の同一性を保てます。期待する要素型がないまま名前付き要素と名前なし要素を混ぜると、名前を暗黙に捨てず拒否します。

## レコードとフィールドの同一性 {#records}

`struct { field: Type; }` は固定されたレコード形状を定義します。レコードリテラルは `{ field: value }` です。フィールド順は形状を変えませんが、完成したレコードの書き込みではフィールド名とフィールド型が正確に一致する必要があります。この struct フィールドの同一性により、単なる `int` フィールドのレコードを `Hour` フィールドのレコードとして扱うことはできません。

```text
type Window is struct {
    title: string[len: 1..80];
    width: u16[1..];
    height: u16[1..];
} where value.width <= 7680 && value.height <= 4320;

let window: Window = { title: "Kakoi", width: 1280, height: 720 };
```

レコード述語は、部品ごとの制約では表せないフィールド間の関係を表せます。候補は `value` として見え、検証は純粋かつ停止可能でなければなりません。

## 列挙バリアントと重み {#enums}

`enum { idle, running, failed }` は異なるバリアントの閉じた集合を定義します。`State.running` のように名前付き enum を通して指定します。各 enum 定義はそれぞれ独自のバリアント領域を持ちます。

```text
type State is enum { idle, running, failed };
type Weather is enum {
    clear @weight(6),
    rain @weight(3),
    storm @weight(1),
};
```

`@weight` 注釈は enum のバリアントに正の整数の抽選重みを与えます。重み付き抽選は言語規則に含まれますが、現在の候補版の実行可能範囲外です。単純な重みなし enum は対応済みです。

## よくある間違い {#common-mistake}

外側のコンストラクタや `base` が部品型を作り直すとは考えないでください。変更するのは外側の同一性だけで、配列要素とレコードフィールドは不変です。

## 練習 {#exercise}

`u8` 要素3個の RGB 配列を定義し、その配列と整数座標を持つ `Pixel` レコードを作ります。どの書き込みが部品を構築し、どれが完成した集約を移すか分類してください。

## リファレンス {#reference}

規範的な[型と制約](/Kakoi/ja/reference/language/#types-and-constraints)の文法と集約の要約を参照してください。

## 次の章 {#next}

[名前付き型](/Kakoi/ja/learn/named-types/)へ進み、領域に同一性を加えたり既存領域を絞り込んだりします。
