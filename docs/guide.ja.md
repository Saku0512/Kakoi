# 時計から始める Kakoi 入門

新しい複数ファイルのプログラムはプロジェクトとして始めます。

```sh
kakoi new hello_world
cd hello_world
kakoi run
```

生成される `Kakoi.toml` は言語エディション 0.4.0 を固定し、
`src/main.koi` は `Hello, world!` を表示します。宣言は `pub` を付けない
限り非公開で、別ファイルの名前を使うには明示的な `use` が必要です。
以下の例は引き続き単一ファイルのエディション 0.4.0 プログラムとして
実行できます。

[English](guide.md) · [コンパイラ v0.5.0 候補版の対応表（英語）](compatibility.md)

この版の `kakoi` をインストールして、リポジトリのルートまたは Linux 版アーカイブの展開先で試します。POSIX 互換のシェルで実行します。先頭の `$` はプロンプトなので入力しません。各対話例は、終端の `KOI` までまとめて貼り付けます。エラーで終了するシェルでは、意図的に失敗する2つの検査を個別に実行してください。

## 1. 深夜0時に何が保存されるか

[clock.koi](../examples/clock.koi) の `hour` は 23 から始まります。1 を足した計算結果は 24 です。書き込み時に `Hour` の `wrap` が適用され、次に読み出す値は 0 になります。

```console
$ kakoi run examples/clock.koi --interpret
Saku 0
```

次はファイルを変更せずに整形の要否を調べます。整形済みなら何も表示せず終了コード 0、変更が必要なら 6 を返します。`--check` を外すと整形して保存します。

```console
$ kakoi fmt --check examples/clock.koi
```

## 2. サイコロの出目を再現する

[die.koi](../examples/die.koi) の `?Die` は `int[1..6]` から値を1つ抽選します。このビルドではシードを固定すると、インタプリタとネイティブ実行で最初の出目が一致します。

```console
$ kakoi run examples/die.koi --seed 2026 --interpret
4
```

```console
$ kakoi run examples/die.koi --seed 2026 -O3
4
```

## 3. ファイル識別子に条件を付ける

[identifier.koi](../examples/identifier.koi) では、先頭が `id-`、末尾が `.koi`、全体が Unicode スカラー値ちょうど8個、UTF-8 で 8〜10 バイトという条件を同時に課します。ASCII 部分の 7 バイトに「海」を足すと 10 バイト、「🐚」なら 11 バイトです。`in` を使うと、代入する前に後者が条件に合うか調べられます。

```console
$ kakoi run examples/identifier.koi --interpret
id-海.koi false
```

[失敗する例](../examples/rejected/identifier.koi) では、11 バイトの名前を `file` に代入します。次の検査はどちらも意図的に終了コード 1 で失敗し、診断を標準エラー出力に表示します。バイト範囲はソース中の代入先の位置、11 は接頭辞と接尾辞を含む**文字列**のバイト数です。

```console
$ kakoi check examples/rejected/identifier.koi
examples/rejected/identifier.koi:4:9: ConstraintViolation [bytes 97..101]: 'file' requires FileId[bytes: 8..10], got 11
  |     let file: FileId = "id-🐚.koi";
  |         ^^^^
```

```console
$ kakoi check examples/rejected/identifier.koi --lang ja
examples/rejected/identifier.koi:4:9: エラー ConstraintViolation [バイト 97..101]: 「file」の制約 FileId[bytes: 8..10] を満たしません。検査した文字列の UTF-8 バイト数は 11 です。
  |     let file: FileId = "id-🐚.koi";
  |         ^^^^
  = ヒント: 代入先の範囲や文字列の条件を確認し、許される値がない場合は制約を見直してください。
```

診断コードで修正例をオフライン検索できます。このファイルでは、初期値を `"id-海.koi"` に戻すと検査に通ります。

```console
$ kakoi explain ConstraintViolation
ConstraintViolation
The value or all possible candidates violate a constraint. Check the destination constraints and supply an admitted value. If the domain is empty, revise its bounds.
Example: fn main(){let hour:int[0..23]=23;print(hour);}
```

## 4. どの出目ならボーナスにできるか

[guard.koi](../examples/guard.koi) の1行目の出力は、順に `Bonus::min`、`Bonus::max`、`Bonus::size` です。`int[2 | 4..5]` の要素は 2、4、5 です。3 が抜けるので要素数は 3 です。`if (roll in Bonus)` が真のときだけ、同じ出目を `Bonus` に代入できます。ここで再抽選すると、その保証は失われます。

```console
$ kakoi run examples/guard.koi --seed 2026 --interpret
2 5 3
bonus 4 10 7
```

出目が 4 なら `9 + base(bonus)` は 13 です。範囲はどちらも 0〜10 ですが、`clamp` は 10 で止まり、`bounce` は超過分の 3 だけ折り返して 7 になります。シード 0 の出目は 6 なので、どちらの変換も行いません。

```console
$ kakoi run examples/guard.koi --seed 0 -O2
2 5 3
ordinary 6
```

## 5. 対話環境で同じ規則を試す

型と変数は次の入力にも引き継がれます。宣言と代入では何も表示されず、2つの式の結果だけが表示されます。`:reset` で状態を消去できます。

```console
$ kakoi repl <<'KOI'
type Position is int[0..10] => bounce;
let mut p: Position = Position(9)
p += 4
p
p in int[4..7]
:reset
:quit
KOI
7
true
```

[戦闘デモ](../examples/battle.koi) は1つの `fn main()` の中でループと抽選を組み合わせます。コンパイラ v0.5.0 は仕様書の5ターンの `attack` プログラムも、ユーザー定義関数、集合の差、名前付き型の変換を含めて実行します。適合性テストとネイティブテストは仕様書からソースを直接抽出し、固定シードで再現します。有限の個数指定・重み付き抽選、制約付き集約型の抽選、正確な `odds` は文書化された制限の範囲で使えます。

## 6. ループの中から値を返す

この節では v0.5.0 候補版のビルドを使います。ワークスペースのバージョンは 0.5.0 で、正確なビルドはリビジョンで識別します。[sum.koi](../examples/sum.koi) の `main` は、1 から 129 までの整数を一度ずつ足す関数 `sum()` を呼び、戻り値を表示します。

```console
$ kakoi run examples/sum.koi --interpret
8385
```

[functions.koi](../examples/functions.koi) は4つの結果を表示します。再帰で求めた 5 の階乗は 120 です。探索関数は2行3列で 23 を返し、二重ループを抜けます。次の関数は巨大な区間の先頭で 7 を返します。最後の関数は空区間を飛ばし、要素が1つの集合から 42 を返します。

```console
$ kakoi run examples/functions.koi -O3
120 23 7 42
```

3つ目の結果を求める `digitOrZero(first())` は、任意の整数を受け取って1桁の非負整数を返す関数に 7 を渡します。`n in int[0..9]` が真なら `return n` が戻り値の制約を満たし、それ以外は 0 を返します。条件を `n >= 0` に変えると 10 も通るため、呼び出されない関数でも `MissingEvidence` になります。別の関数の戻り値を検査しても、その引数の範囲は絞り込まれません。

引数は左から右へ一度ずつ評価します。引数の受け渡しと結果の返却の際にそれぞれの制約を適用します。値を返す関数は、到達可能なすべての終了経路で値を返す必要があります。インタプリタとネイティブ実行のどちらも `main` を含む同時呼び出しの上限は256フレームです。さらに深く呼び出すと `RecursionLimit` で停止します。

`kakoi check --declarations FILE` は `main` を省略したファイルでも、呼び出されない関数を含むすべての本体を検査します。実行ファイルは生成しません。整形の要否は `kakoi fmt --declarations --check FILE` で確認できます。通常の検査・ビルド・実行には引数がなく戻り値が `void` の `main` が必要です。

```console
$ kakoi check --declarations examples/functions.koi
```

REPL は成功した宣言を保持します。相互再帰する関数は同じ入力でまとめて定義してください。呼び出し元のローカル変数を関数から直接参照できないため、値は引数で渡します。

```console
$ kakoi repl <<'KOI'
fn twice(x:int)->int{return x+x;}
twice(21)
:quit
KOI
42
```

Coq との比較対象は選定した入力の判定と主診断のコード・バイト範囲です。出力や抽選順はインストール後の実行テストで照合します。これらの検査から Rust コンパイラ、LLVM への変換、ランタイム、生成バイナリ一般の正しさまでは証明できません。

v0.5.0 候補版の `-O0`〜`-O3` の意味論・性能比較、LLVM と Rust の境界、
証明の限界はリポジトリ内の `docs/performance/v0.5.0-qualification.ja.md`
にまとめています。既定の最適化レベルは引き続き `-O0` です。

## 7. 日割り料金を正確に計算する

[prorated-charge.koi](../examples/prorated-charge.koi) は正確な `rational` 演算、検査付き整数変換、明示した四捨五入を使います。インタプリタは2進浮動小数点の誤差を入れず、正規化した分数と最終的なセント額を表示します。

```console
$ kakoi run examples/prorated-charge.koi --interpret
rate 2999 cents per 60 minutes
below 92969/60 1549
half 2999/2 1500
above 86971/60 1450
bounds 0 65535
```

## 8. 予約バッチを検証して更新する

[booking-batch.koi](../examples/booking-batch.koi) は予約を制約付き配列に格納し、部屋 ID が昇順かつ重複しないことを要求し、ネストしたフィールドをアトミックに更新します。ネイティブ `-O3` でもインタプリタと同じバッチを出力する必要があります。

```console
$ kakoi run examples/booking-batch.koi -O3
rooms [101, 205, 410]
original [{600, Saku, 101, 540, 7}, {660, Mina, 205, 600, 8}, {780, Alex, 410, 720, 9}]
updated [{600, Saku, 101, 540, 7}, {690, Mina, 205, 600, 8}, {780, Alex, 410, 720, 9}]
```
