<p align="center">
  <img src="assets/kakoi.svg" width="128" height="128" alt="Kakoi">
</p>

# Kakoi

[English](README.md) · 日本語 · [ドキュメント](https://saku0512.github.io/Kakoi/ja/) · [言語仕様書 v0.4.0（英語）](docs/language-specification.md) · [コンパイラのロードマップ（英語）](ROADMAP.md) · [脆弱性の非公開報告](SECURITY.ja.md)

Kakoi（カコイ）は、静的型付けプログラミング言語です。型ごとに、値が満たすべき条件と、計算結果がその範囲を外れたときの振る舞いを定義できます。

## 23時に1時間を足すとどうなるか

ソースファイルの拡張子は `.koi` です。次の例では、23時から1時間進めたときの動作を、変数 `hour` の型で定めています。

```text
type Hour is int[0..23] => wrap;
type Name is string[len: 1..16];

fn main() {
    let name: Name = "Saku";
    let mut hour: Hour = 23;
    hour += 1;
    print(name, hour);  // Saku 0
}
```

`Hour` には `=> wrap` を指定しているため、23 に 1 を足して代入すると 0 に戻ります。`Name` には、Unicode スカラー値を1〜16個含む文字列を指定できます。

Kakoi では、制約違反をできる限りコンパイル時に検出することを目指しています。実行時の入力によって制約を満たすかどうかが変わる場合は、コード上で明示的に検査します。

## Linux で時計を動かす

glibc を使う Linux x86-64 でソースからビルドするには、[導入手順（英語）](docs/compiler.md#install-from-source)に沿って Rust 1.85 以降、LLVM 19.1.7、C コンパイラのリンク用ドライバを用意してください。公開済み v0.5.0 には[7種類のネイティブ配布物（英語）](docs/native_distribution.md)があります。この v0.6.0 開発ブランチでは言語仕様 v0.4.0 のプロジェクトとモジュールを追加しています。ソースビルドでは、リポジトリのルートで次のコマンドを実行します。

```sh
sh scripts/install.sh
export PATH="$HOME/.local/bin:$PATH"
kakoi doctor
kakoi check examples/clock.koi
kakoi build examples/clock.koi -o clock
./clock
kakoi run examples/clock.koi
```

`kakoi doctor` はツールチェーンを検査し、テスト用のプログラムをリンクします。ネイティブビルドと実行では、`-O0` から `-O3` までの[最適化レベル（英語）](docs/compiler.md#optimization-levels)を指定できます。

`./clock` と `kakoi run` はどちらも `Saku 0` と改行を出力します。`kakoi run examples/clock.koi --interpret` では、中間表現をインタプリタで実行できます。[コンパイラのガイド（英語）](docs/compiler.md#follow-a-write-through-the-compiler)では、型付き中間表現、LLVM IR、アセンブリ、オブジェクトファイルの出力方法も紹介しています。

## サイコロの出目をボーナスに使う

[日本語の入門ガイド](docs/guide.ja.md)と[英語版](docs/guide.md)では、出目の再現、識別子の UTF-8 バイト数超過の診断、正確な料金計算、予約バッチの検証を試せます。[対応表（英語）](docs/compatibility.md)は公開済みコンパイラ v0.5.0 の機能を記録しています。7種類の[対応環境](docs/native-platforms.md)を確認できます。開発中のコンパイラ v0.6.0 は、従来の単一ファイルとの互換性を保ちながら言語エディション v0.4.0 を対象にします。

## 値の制約を試す

[チュートリアル（英語）](docs/tutorial.md)では、各エラーを1か所の修正で解消します。右端の例は意図的に失敗し、終了コード 1 を返します。

| テーマ | 実行できる例 | エラーになる例 |
| --- | --- | --- |
| 双方向の折り返し | [wrap.koi](examples/scalars/wrap.koi) | [`InvalidPolicy`](examples/scalars/rejected/wrap.koi) |
| 厳格な範囲 | [strict.koi](examples/scalars/strict.koi) | [`ConstraintViolation`](examples/scalars/rejected/strict.koi) |
| `base` による名前付き型の変換 | [nominal.koi](examples/scalars/nominal.koi) | [`WrongType`](examples/scalars/rejected/nominal.koi) |
| 64ビットを超える整数 | [big-int.koi](examples/scalars/big-int.koi) | [`ZeroDivisor`](examples/scalars/rejected/big-int.koi) |
| Unicode スカラー値の個数 | [unicode.koi](examples/scalars/unicode.koi) | [`ConstraintViolation`](examples/scalars/rejected/unicode.koi) |

```sh
kakoi run examples/scalars/wrap.koi --interpret
kakoi run examples/scalars/wrap.koi -O3
kakoi check examples/scalars/rejected/strict.koi
```

どちらの実行でも `0`、`23` の順に1行ずつ表示されます。最後の検査は、99 に 2 を足した 101 が上限の 100 を超えるため失敗します。ネストした `if`・`else if`・`else` と `&&`・`||` の短絡評価を利用できます。[整数集合、要素数・最小値・最大値、所属判定](docs/compiler.md#integer-sets-and-membership) にも対応しています。整数の閉区間に範囲外の値を書き込むときは、[最も近い端点に収める `clamp` と、端点で反射させる `bounce`](docs/compiler.md#integer-boundary-policies) を指定できます。[文字と文字列の制約](docs/compiler.md#characters-and-strings)では、文字領域、UTF-8のバイト数、接頭辞、接尾辞、処理量に上限のあるパターンを指定できます。[有限整数集合のループ](docs/compiler.md#finite-integer-loops)では、重複する値をまとめ、小さい順に1回ずつ処理します。`kakoi run examples/sum.koi` を実行すると `8385` が表示され、`kakoi run examples/functions.koi -O3` では[再帰と二重ループからの早期リターン](examples/functions.koi)を試せます。`kakoi run examples/reservation.koi` は v0.3.0 のレコードと述語の例です。

`kakoi check` では、整数または真偽値を1つ抽選する式について、[条件による候補の絞り込みと、分岐後の変数の組み合わせ](docs/compiler.md#guarded-writes-and-correlated-branches)を検査できます。抽選で取り得る値をすべて考慮します。どちらの実行方式でも[単一・個数指定の抽選](docs/draws-v050.md)、有限な複合値、重み付き enum、型全体の乱数補正を利用できます。`kakoi run examples/die.koi` で6面のサイコロを振れます。途中に空きがある集合で、小さい順に4番目の値を指定するには `KAKOI_TEST_RANKS=3 kakoi run examples/gapped.koi --interpret` を実行します。`2` が表示されます。

[`kakoi fmt --check examples/clock.koi`](docs/compiler.md#format-a-program) では、ファイルを書き換えずに整形の要否を確認できます。`--check` を外すとファイルを整形して保存します。[`kakoi repl`](docs/compiler.md#interactive-sessions) で `let mut h: int = 23;`、`h += 1;`、`h` を1行ずつ入力すると、`24` と表示されます。`:reset` で最初からやり直し、`:quit` で終了できます。

## 5ターンの戦闘を再現する

[戦闘デモ](examples/battle.koi)では、HP 25 から始めて、HP が残っているターンごとに 1〜8 のダメージを抽選します。同じシードを指定して、両方の実行方式で試せます。

```sh
kakoi run examples/battle.koi --seed 2026 --interpret
kakoi run examples/battle.koi --seed 2026 -O3
```

どちらも HP が 7 残り、最後に `Survived` と表示されます。[出力の全文と再現条件](docs/compiler.md#replay-a-five-turn-battle)も確認できます。このデモは `main` だけで動きます。次の節で扱う言語仕様の例では、別途 `attack` 関数を定義しています。

## Coq での検証

[冒頭の時計の例](proofs/SpecProgram.v)と、[仕様書の攻撃ダメージ計算例](proofs/Attack.v)を UTF-8 の原文から検証しています。前者は `Saku` と `0` を出力して正常終了します。後者は任意の乱数入力に対して型安全で、5回とも最大ダメージなら HP は 60、20、0、0、0 と変化します。

Coq 8.20.1 と Python 3.9 以降で `sh proofs/check.sh` を実行すると、仕様書の原文との一致と証明を再検証できます。[検査器の対応範囲](docs/type-safety.md#checking-function-modules)で書いた別のファイルは `sh proofs/check.sh path/to/program.koi` で検証できます。

検査に失敗すると[英語の診断](docs/type-safety.md#diagnostic-results)が表示されます。厳格な `int[0..9]` に `10` を代入すると **Constraint violation**（制約違反）、`?int[0..10]` を代入すると **Cannot prove constraint**（証明不足）になります。Coq では実行用のファイルを [`Checking.checkProgram`](proofs/Checking.v)、宣言断片を `Checking.checkDeclarations` で検査できます。指定した深さでの受理と拒否の両方について、[形式化した判定規則との一致](docs/type-safety.md#source-judgments-at-a-fixed-depth)を証明しています。

名前解決後のモジュールについて、[宣言的な型付け規則](proofs/Judgments.v)と型検査器の判定が一致することを証明しました。同じモジュールを[直接解釈した結果](proofs/Direct.v)とコンパイル後の実行結果も、任意の有限の実行スケジュールで、出力バイト列やエラーを含めて[一致します](proofs/Correspondence.v)。ソースコードの解釈を含む [言語仕様 v0.3.0 全体との一致](docs/type-safety.md#7-scope-of-the-result)は未証明です。

[検査器から独立した Coq の規則](docs/type-safety.md#independent-rules-and-their-correspondence-proofs)を定義し、通常のトークン、binary64 演算、範囲、正規表現、関数呼び出し、出力、操作権限、状態遷移、重み付き抽選について、規則ごとに実装との対応を証明しました。言語仕様 v0.3.0 では[受理判定に使える根拠](docs/language-specification.md#static-checking)を定めました。[`x - x` の検証例](docs/type-safety.md#why-proof-capabilities-matter)では、最適化で結果がゼロだと証明できても、受理判定には区間演算の結果を使います。

言語仕様 v0.3.0 の判定表全30行を[回帰テスト](proofs/DecisionTests.v)にしました。拡張機能の選択、反復回数の上限に達した場合の検査未完了、診断位置の扱いを含む[証明範囲](docs/type-safety.md#proof-boundaries)を公開しています。

## 開発状況

[Kakoi 言語仕様 v0.4.0](docs/language-specification.md) を正式版として公開しました。コンパイラは言語仕様と別にバージョンを管理しています。[リリース一覧](https://github.com/Saku0512/Kakoi/releases)、[公開済み v0.5.0 のネイティブ配布手順（英語）](https://github.com/Saku0512/Kakoi/blob/v0.5.0/docs/native_distribution.md)、[現在の開発版の導入手順（英語）](docs/native_distribution.md)を参照してください。

[コンパイラ 0.1.0](https://github.com/Saku0512/Kakoi/blob/v0.1.0/docs/compiler.md#supported-source) で上の時計と `main` だけを使う戦闘デモをネイティブ実行できます。[Rust + LLVM による開発計画](ROADMAP.md)では、公開済み v0.5.0 で別の `attack` 関数を使う仕様書の5ターンの例を実行でき、開発中の v0.6.0 でマニフェストプロジェクトとモジュールを追加します。安定版の目標は v1.0.0 です。

[Coq の型検査器](proofs/Modules.v)は、スカラーと複合型の式、関数、スコープ、制約、集合、有限ループ、抽選、正確な確率計算、寿命属性、型遷移を扱います。整数区間の要素数とループ回数に固定上限はありません。[健全性定理](docs/type-safety.md#checking-function-modules)は検査器が受理したプログラムを対象とします。文法の全生成規則をテストしています。

プロジェクトの標準言語は英語です。[`kakoi check FILE --lang ja`](docs/compiler.md#explain-a-code-or-check-in-japanese) で、エラーの原因や修正のヒントを日本語で確認できます。`kakoi explain ConstraintViolation` のように診断コードを指定すると、英語の解説と修正例をオフラインで表示できます。JSON の診断は英語のままです。

## 開発への参加とライセンス

[貢献ガイド](CONTRIBUTING.md) · [変更履歴](CHANGELOG.md) · [第三者の著作権・ライセンス表示](THIRD_PARTY_NOTICES.md)

Kakoi 独自のソースコード、証明、文書、サンプル、ロゴ、マスコットを含むすべての成果物には [MIT ライセンス](LICENSE) が適用されます。第三者の成果物にはそれぞれの利用条件が適用されます。

<p align="center">
  <img src="assets/mascot.png" width="200" height="200" alt="Kakoiのマスコットのヤドカリ">
</p>
