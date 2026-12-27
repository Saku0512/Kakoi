# Kakoi Book

この本は Kakoi 言語エディション v0.3.0 の体系的な学習ルートです。Kakoi を初めて使うプログラマーと、型を中心に信頼できるデータを扱う設計を検討する読者の両方を対象にしています。

> Kakoi v0.3.0 は開発プレビューです。本書の例はこのリポジトリのコンパイラで検査し、実装上の制限が関係する場所では明記します。

## 読み方を選ぶ {#reading-modes}

### 最初から順に読む {#mode-sequential}

コンパイラを導入し、時計プログラムを動かしてから章を順番に進みます。背景にあるモデルを使える段階で、必要な構文を導入するルートです。

### 型システムを一巡する {#mode-types}

ほかの言語の経験がある場合は、基本の型と制約から始め、実践プログラムに戻って境界の動作を文脈の中で確認できます。

### ハンドブックとして使う {#mode-handbook}

章ナビゲーションとページ内目次から、必要な概念へ直接移動できます。厳密な文法、診断、CLI の動作、コンパイラの制限は[リファレンス](/Kakoi/ja/reference/)にまとめています。

## Part I：基礎 {#getting-started}

- [設計思想](/Kakoi/ja/learn/philosophy/)で、正しい値の集合、制約、境界ポリシー、保守的な証明境界を学びます。
- [はじめに](/Kakoi/ja/learn/getting-started/)で、インストールから完全な `.koi` 時計まで進み、検査・インタープリタ実行・ネイティブ実行を比較します。
- [束縛と値](/Kakoi/ja/learn/bindings-and-values/)で、`let`、`var`、注釈、推論、宣言型とフロー型、名前上の同一性、コンストラクタ、`base` を扱います。

## Part II：基本の型 {#fundamental-types}

- [型の全体像](/Kakoi/ja/learn/types/)で、すべてのプリミティブ型、集約カテゴリ、結果専用の `void` を一覧します。
- [数値](/Kakoi/ja/learn/numbers/)で、任意精度・固定幅整数、binary64 の `float`、正確な `rational` 値を学びます。
- [bool・char・string](/Kakoi/ja/learn/bool-char-string/)で、論理、Unicode スカラ、UTF-8 バイト数、テキスト制約を学びます。

## Part III：ドメインモデリング {#domain-modeling}

- [配列・レコード・列挙](/Kakoi/ja/learn/arrays-records-enums/)で、集約の形、リテラル推論、部品型の不変性、バリアント、重みを学びます。
- [名前付き型](/Kakoi/ja/learn/named-types/)で、名前上の同一性、直接の絞り込み、コンストラクタ、`base` による意図的な変換を学びます。
- [制約](/Kakoi/ja/learn/constraints/)で、区間、選択肢、構造条件、述語、所属判定、絞り込みを扱います。
- [境界動作](/Kakoi/ja/learn/boundary-behavior/)で、strict な拒否、方向付き修正、置換、独自分岐、拡張アクションを比較します。

## 実践の予告 {#going-further}

[予約チュートリアル](/Kakoi/ja/learn/reservation/)では、正しいレコードを作り、拒否された区間を修正します。後の Part で扱う集約・境界・診断を短く先取りできます。
