# 時計から始める Kakoi 入門

[English](guide.md) · [コンパイラ v0.1.0 の対応表（英語）](compatibility.md)

この版の `kakoi` をインストールして、リポジトリのルートまたは Linux 版アーカイブの展開先で試します。POSIX 互換のシェルで実行します。先頭の `$` はプロンプトなので入力しません。最後の対話例は、終端の `KOI` までまとめて貼り付けます。エラーで終了するシェルでは、意図的に失敗する2つの検査を個別に実行してください。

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
examples/rejected/identifier.koi:4:9: ConstraintViolation [bytes 96..100]: 'file' requires FileId[bytes: 8..10], got 11
  |     let file: FileId = "id-🐚.koi";
  |         ^^^^
```

```console
$ kakoi check examples/rejected/identifier.koi --lang ja
examples/rejected/identifier.koi:4:9: エラー ConstraintViolation [バイト 96..100]: 「file」の制約 FileId[bytes: 8..10] を満たしません。検査した文字列の UTF-8 バイト数は 11 です。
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
type Position = int[0..10] => bounce;
var p = Position(9)
p += 4
p
p in int[4..7]
:reset
:quit
KOI
7
true
```

[戦闘デモ](../examples/battle.koi) は1つの `fn main()` の中でループと抽選を組み合わせます。コンパイラ v0.1.0 では、別のユーザー定義関数、集約型、個数指定の抽選、拡張機能は使えません。
