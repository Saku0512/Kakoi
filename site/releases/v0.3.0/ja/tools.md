# ツール

Kakoi は、検査、実行、ネイティブビルド、整形、解説を1つのコマンドラインインターフェースにまとめています。

## ソースファイルを扱う {#source-workflow}

実行前は `kakoi check`、インタプリタで動かすときは `kakoi run --interpret`、ネイティブ成果物を作るときは `kakoi build` を使います。[CLI コマンドリファレンス](/Kakoi/ja/reference/cli/)にコマンド一覧、[コンパイラリファレンス](/Kakoi/ja/reference/compiler/)に結果と上限があります。

## ツールチェーンを調べる {#toolchain}

`kakoi doctor` はローカルのコンパイラ、LLVM、リンカ、ランタイムの構成を検査します。対応ホストと前提条件は[インストールガイド](/Kakoi/ja/setup/)にあります。
