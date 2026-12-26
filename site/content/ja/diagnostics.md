# 診断

安定した機械可読レコードには `kakoi check FILE --diagnostic-format=json` を使います。JSON の `code` とバイト範囲は互換性フィールドですが、人向けの文言は変更される場合があります。日本語のテキスト診断には `--lang ja` を加えます。JSON は言語の指定に依存しません。

## ConstraintViolation {#constraint-violation}

値を代入先の制約へ書き込めません。代入先の範囲、文字列条件、`where` 述語を確認してください。予約チュートリアルでは逆順の区間を `start: 540, end: 600` に変更します。

## WrongType {#wrong-type}

代入元と代入先の型に互換性がありません。内部の値が同じでも名義型は区別されます。`room` には `RoomId(101)`、`user` には `UserId(7)` を構築し、入れ替えないでください。

## ResourceLimit {#resource-limit}

プログラムを判定する前にコンパイラの作業上限へ達しました。終了コード4は検査未完了であり、ソースの拒否ではありません。入力または解析の複雑さを減らし、通常のソースで到達した場合は再現例を報告してください。

## その他のコード {#other-codes}

`InvalidToken` と `SyntaxError` は字句・文法の失敗、`InvalidDeclaration`、`DependencyCycle`、`UnknownType` は宣言の失敗です。`InvalidOperation`、`InvalidPolicy`、`MissingEvidence`、`PredicateError`、`MissingReturn` は後続の検査で使います。`UnsupportedCore` はこのコンパイラリリースで未対応の正しい core 機能を示します。オフラインの説明は `kakoi explain CODE` で表示できます。
