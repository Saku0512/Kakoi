# Kakoi 言語

Kakoi は、許される値と境界動作を型に記述します。この概要は、考え方を解説する Book と規範的な仕様節を対応付けます。言語エディション v0.3.0 とコンパイラリリース v0.3.0 は別の版で、対応上限はコンパイラリファレンスに属します。

## 値から始める {#values-first}

型は保存可能な正しい値の集合です。制約が集合を狭め、名前が同一性を与え、ポリシーが領域外候補を受け取った代入先の適格な応答を選びます。[設計思想](/Kakoi/ja/learn/philosophy/)と[型の全体像](/Kakoi/ja/learn/types/)から始め、規範的な[型と制約](/Kakoi/ja/reference/language/#types-and-constraints)を使ってください。

## 制約と根拠 {#constraints-and-evidence}

区間、選択肢、文字列・配列条件、純粋な `where` 述語が領域を記述します。所属判定は元の値を観測し、変更していない候補を絞り込めますが、修正ポリシーを実行しません。[制約](/Kakoi/ja/learn/constraints/)で学び、[静的検査](/Kakoi/ja/reference/language/#static-checking)で判定を確認します。

## 境界を明示する {#boundaries}

strict な拒否が既定です。適格な領域は方向付き修正や領域全体からの置換を使えますが、ポリシーが保存領域を広げたり互換性のない同一性を修復したりはしません。[境界動作](/Kakoi/ja/learn/boundary-behavior/)でモデルを学び、[仕様の境界動作](/Kakoi/ja/reference/language/#boundary-behavior)で正確な適用条件を確認します。

## プログラムでもモデルを保つ {#programs}

束縛、フィールド、要素、引数、戻り値は型付きの代入先です。条件と所属判定はフロー上の根拠を与え、有限ループは証明済み領域を列挙し、関数呼び出しは引数と結果の両方を検査します。[制御フローと関数](/Kakoi/ja/learn/control-flow/)へ進んでください。

## レコード {#records}

`struct` は固定された名前付きフィールドを定義します。レコードリテラルは各フィールドを代入先に合わせて構築し、純粋な述語で完成後のフィールド間を関係付けられます。構築後の部品型は不変です。[集約の章](/Kakoi/ja/learn/arrays-records-enums/)でモデルを解説します。

## 列挙型 {#enums}

`enum` は異なるバリアントの閉じた集合を定義し、型名を通して選択します。単純なバリアントは候補コンパイラの範囲で、重みと広い抽選規則は別に文書化した言語機能です。

## 文字集合 {#character-sets}

`char` は Unicode スカラ値1個を含みます。名前付き文字領域は、スカラ数の `len`、UTF-8 の `bytes` と独立して、`chars` で文字列の全スカラを制約できます。

## パターン {#patterns}

`string[pattern: /.../]` は Kakoi の有界な文字列全体パターン言語を適用します。候補版は、キャプチャ、後方参照、先読み・後読み、フラグを含まない文書化された正規部分集合に対応します。

## where 述語 {#where-predicates}

純粋で停止可能な `where` 述語は、通常の部品検査後にスカラまたは完成レコードを絞り込みます。暗黙の `value` は候補です。検証で I/O、抽選、書き込みは実行できません。

## 対応する例 {#supported-example}

次の完全なプログラムは、文書化されたコンパイラ v0.3.0 候補版の範囲だけを使います。ドキュメント検証器は正確なバイト列を検査・解釈実行し、`confirmed ABC 540 600` を期待します。

```kakoi
type Status is enum { pending, confirmed };
type Upper is char['A'..'Z'];
type Code is string[len: 3, chars: Upper, pattern: /[A-Z]{3}/];
type Window is struct { start: int[0..1440]; end: int[0..1440]; } where { value.start < value.end };

fn main() {
    let status = Status.confirmed;
    let code: Code = "ABC";
    let window: Window = { start: 540, end: 600 };
    print(status, code, window.start, window.end);
}
```

## 仕様・実装・上限 {#compiler-limits}

言語エディションには、配列、正確な rational、float、個数指定・重み付き抽選、別に有効化する拡張が含まれます。候補コンパイラが実装するのは文書化された部分集合で、正しい未対応 core 構文は `UnsupportedCore` を報告します。リソース枯渇は受理・拒否ではなく未完了の検査です。

[次のステップ](/Kakoi/ja/learn/next-steps/)で文書を使い分け、規範的な境界は[適合性と上限](/Kakoi/ja/reference/language/#conformance-and-limits)で確認します。実装済みソースと正確なリソース上限には[コンパイラリファレンス](/Kakoi/ja/reference/compiler/)を使ってください。
