# ツール

Kakoi は、検査、インタープリタ、ネイティブビルド、整形、対話作業、診断、ツールチェーン検査を1つのコマンドラインドライバーにまとめています。このページでは作業手順を選び、正確な呼び出し形式は [CLI コマンドリファレンス](/Kakoi/ja/reference/cli/)で確認します。

## 実行前に検査する {#check}

`kakoi check` はモジュールを構文解析・名前解決・検査し、実行ファイルを作らず実行もしません。成功時は何も表示しません。実行可能な `main` を持たない宣言断片では `--declarations`、自動化では `--diagnostic-format=json` を追加します。[検査して実行](/Kakoi/ja/reference/cli/#check-run)と[コンパイラの結果契約](/Kakoi/ja/reference/compiler/#results-and-limits)を参照してください。

## インタープリタまたはネイティブで実行する {#run}

`kakoi run --interpret` は検査後に型付きインタープリタを選びます。完全なコマンドでは `run` の直後にソースパスを置き、例は `kakoi run examples/clock.koi --interpret` です。

`kakoi run FILE -O0` は検査、変換、リンクを行い、一時的なネイティブプログラムを実行します。`-O1` から `-O3` は別のネイティブ最適化レベルで、`--interpret` と同時には使えません。両経路は同じ観測可能な結果を保つ必要があります。[検査して実行](/Kakoi/ja/reference/cli/#check-run)と[コンパイラリファレンス](/Kakoi/ja/reference/compiler/)を参照してください。

## ネイティブ成果物を作る {#build}

`kakoi build` は実行せずに実行ファイルを作ります。出力先は `-o PATH`、最適化は `-O0` から `-O3` の1つを使います。ターゲットは現在対応するホストツールチェーンです。[実行ファイルを作る](/Kakoi/ja/reference/cli/#build)を参照してください。

## 整形して対話的に作業する {#format-and-repl}

`kakoi fmt` はソースを標準レイアウトへ書き換えます。`--check` は変更せず、変更不要なら0、整形で変わるなら6を返します。`kakoi repl` は成功した宣言と束縛を入力間で保ち、`:reset` でセッションを消去、`:quit` で終了します。正確な動作と対応構文は[コンパイラリファレンス](/Kakoi/ja/reference/compiler/)にあります。

## 説明して環境を調べる {#explain-and-doctor}

`kakoi explain` は安定診断コードを1つ受け取り、検査可能な例を含むオフライン説明を表示します。`kakoi doctor` はローカルのコンパイラ、LLVM ツール、リンカ、ランタイムの前提条件を調べます。[環境を確認する](/Kakoi/ja/reference/cli/#check-setup)を使い、前提が不足していれば[インストール](/Kakoi/ja/setup/)へ戻ります。

## テストして再現する {#test-and-reproduce}

`sh scripts/check.sh` はソースチェックアウトでリポジトリ全体の検査手順を実行します。これはリポジトリのスクリプトであり、`kakoi` のサブコマンドではありません。文書中の1つの例では、明示的な `check` と両方の `run` 経路を優先します。抽選には `--seed N` を加え、`kakoi --version` を記録し、stdout、stderr、終了値を比較します。

ツールが報告するのは現在のコンパイラ実装です。その部分集合の外を含む言語定義には[完全な言語仕様](/Kakoi/ja/reference/language/)を使ってください。
