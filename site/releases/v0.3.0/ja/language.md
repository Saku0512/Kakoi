# 言語リファレンス

このページは、言語エディション v0.3.0 の一部を実装するコンパイラ v0.3.0 を説明します。言語エディションとコンパイラリリースは別のバージョンです。[言語仕様](https://github.com/Saku0512/Kakoi/blob/release/v0.3.0/docs/language-specification.md)はコンパイラが対応する部分より広い範囲を定義します。

## 対応する例 {#supported-example}

型宣言では名前と定義の間に `is` を使い、`=` は値の代入演算子として残します。次の完全なプログラムは、単純な enum、Unicode 文字ドメイン、`chars`、パターン、レコード、純粋な `where` 述語を組み合わせます。ドキュメントテストは、このリリースブランチのコンパイラで以下のバイト列を検査して解釈実行します。出力は `confirmed ABC 540 600` です。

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

## レコード {#records}

`struct` は固定されたレコードの形を宣言します。レコードリテラルではすべてのフィールド名を指定し、`.` でフィールドを選択します。完成したレコードへの書き込みでは構成要素の型が不変です。コンパイラ v0.3.0 は予約に必要な構築、選択、等価性と互換性がある membership、ガードによる絞り込みに対応します。配列とレコードの変更は未対応です。

## 列挙型 {#enums}

`enum` は `type Status is enum { pending, confirmed };` のようにペイロードを持たない異なる variant を宣言します。`Status.confirmed` のように選択します。コンパイラは単純な variant、表示、等価性に対応します。ペイロード付き variant と網羅的パターンマッチは未対応です。

## 文字集合 {#character-sets}

`char` の範囲は Unicode スカラー値の集合です。`string[chars: Allowed]` は、文字列中のすべてのスカラー値が指定した文字ドメインに属することを要求します。スカラー値を数える `len`、UTF-8 バイトを数える `bytes` とは別の制約です。

## パターン {#patterns}

`string[pattern: /.../]` は Unicode スカラー列の全体に一致します。対応する正規部分集合には、リテラル、文字クラス、グループ、選択、回数指定があります。キャプチャ、後方参照、先読み・後読み、フラグはありません。フォーマッターはパターンの区切りとバイト列を保持します。

## where 述語 {#where-predicates}

純粋な `where` 述語はスカラーまたは完成したレコードを絞り込みます。`where { value.start < value.end }` の `value` は候補のレコードです。フィールド制約をレコード述語より先に検査するため、宿泊者名と区間が両方不正なら、名前の診断が先になります。述語では I/O、抽選、書き込みを実行できません。

## コンパイラの上限 {#compiler-limits}

コンパイラはトークン数、数値リテラルの桁数、入れ子、ループランクの移動、フローの選択肢、解析作業量に上限を設けます。判定前に上限へ達すると終了コード4と `ResourceLimit` を返し、受理・拒否のどちらにもなりません。実行時の呼び出しは `main` を含む256フレームまでです。正確な値は[コンパイラの上限](https://github.com/Saku0512/Kakoi/blob/release/v0.3.0/docs/compiler.md#results-and-limits)を参照してください。

## 未対応の機能 {#deferred-features}

コンパイラ v0.3.0 は配列、レコードの変更、ペイロード付き enum、網羅的パターンマッチ、個数指定の抽選、拡張機能に未対応です。未実装の core 構文を使った正しいソースは終了コード3の `UnsupportedCore` になります。言語仕様だけをコンパイラの対応表として使わないでください。
