# Kakoi 言語仕様 v0.3.0

このページは日本語の早見表です。規範となる全規則、全 EBNF、判断表、適合性テストは同じサイトの[英語版完全仕様](/Kakoi/en/reference/language/)で確認できます。

## プログラムと式 {#programs-and-expressions}

ソースは UTF-8 の `.koi` ファイルです。実行可能プログラムは引数を取らず `void` を返す `fn main()` を一つ持ちます。宣言、文、式の完全な文法は次の形を中心に構成されます。

```ebnf
program     = { declaration }
declaration = "type" ID "is" typeSpec ";" | familyDecl | function
function    = "fn" ID "(" [ parameters ] ")" [ "->" typeExpr ] block
statement   = ( binding | assignment | call | "return" [ expr ] ) ";"
            | conditional | "for" "(" ID "in" typeExpr ")" block
binding     = ( "let" | "var" ) ID [ ":" typeExpr ] "=" expr
assignment  = ID ( "=" | "+=" | "-=" ) expr
```

## 型と制約 {#types-and-constraints}

`type Name is ...;` が名前付き型を宣言します。プリミティブは `int`、固定幅整数、`float`、`rational`、`bool`、`char`、`string`、`void` です。`array<T>`、`struct`、`enum` を組み合わせられます。

```ebnf
typeExpr    = setTerm { "|" setTerm }
setTerm     = typeAtom { ( "&" | "\\" ) typeAtom }
constraint  = "[" condition { "," condition } "]"
            | "(" span ( "]" | ")" ) | "[" span ")"
span        = ( constant ".." [ constant ] | ".." constant ) [ "step" INT ]
```

## 静的検査 {#static-checking}

コンパイラは名前、型、制約、到達可能な値域、分岐で得た証拠を追跡します。保存先の全候補が制約内にあると証明できない場合は、明示的な `in` ガードを使います。

## 境界動作 {#boundary-behavior}

既定は `strict` です。`clamp`、`wrap`、`bounce`、`random`、`respawn(...)`、`die` と underflow/overflow の分岐ポリシーを宣言できます。

## 集合とサンプリング {#sets-and-sampling}

型位置の `|`、`&`、`\` は和・積・差を作ります。`x in T` は元の候補を検査し、`?T` は有限集合から値を選びます。

## 拡張 {#extensions}

`odds`、値寿命、型遷移はオプション拡張です。拡張を有効にしないコンパイラは対応構文を明示的に診断します。

## 適合性と上限 {#conformance-and-limits}

完了した受理・拒否と、資源上限で中断した未完了結果は区別されます。最適化は静的判断と観測可能な動作を保存しなければなりません。
