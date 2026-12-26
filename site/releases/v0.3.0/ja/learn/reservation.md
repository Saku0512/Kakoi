# 予約チュートリアル

この手順では v0.3.0 リリースブランチからビルドしたコンパイラを使います。動作する時計から始め、正しい予約を構築し、検査で拒否された時間区間を修正します。

## 時計から始める {#start-from-clock}

先に[最初のプログラム](/Kakoi/ja/learn/clock/)を完了してください。`kakoi check` が成功すると何も表示されず、どちらの実行経路でも `Saku 0` が表示されます。

## 予約をモデル化する {#model-a-reservation}

完全な[予約のソース](https://github.com/Saku0512/Kakoi/blob/release/v0.3.0/examples/reservation.koi)では、異なる `RoomId` 型と `UserId` 型を使います。`GuestName` は長さ制約とパターンを組み合わせます。`Reservation` レコードは各フィールドの制約を先に検査し、その後 `where` 述語で `start < end` を検査します。

```console
$ kakoi run examples/reservation.koi --interpret
confirmed 101 7 Saku 540 600
accepted 101 7 Saku 540 600
rejected
rejected
```

最初の2行は正しい構築です。長さが0の区間と空の宿泊者名は、外部入力と同じ形の `Request` レコードを `in` で検査するため、プログラムを停止せず `rejected` を表示します。

## 拒否された区間を修正する {#correct-an-interval}

[逆順の区間](https://github.com/Saku0512/Kakoi/blob/release/v0.3.0/examples/rejected/reservation-reversed.koi)は `Reservation` に `start: 600`、`end: 540` を直接代入します。検査は終了コード1で失敗し、安定した診断コードを報告します。

```console
$ kakoi check examples/rejected/reservation-reversed.koi --diagnostic-format=json
ConstraintViolation
```

レコードの値を `start: 540, end: 600` に変更します。半開区間の長さが正になり、`kakoi check` は何も表示せず成功します。名義型のコンストラクターは対応するフィールドで使ってください。`RoomId` と `UserId` の入れ替えは別の `WrongType` エラーです。

## 検証する範囲 {#verification-boundary}

ドキュメントテストは、正しいプログラムと2つの失敗する検査を対応するソース版コンパイラで実行します。出力バイトと JSON 診断コードを英語・日本語で比較します。Rust/Coq の適格性確認は選定したソース判定と主診断の範囲を比較しますが、LLVM への変換や生成されたすべての実行ファイルを証明するものではありません。
