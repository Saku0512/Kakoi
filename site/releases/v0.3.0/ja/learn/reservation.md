# 予約チュートリアル

## 学習目標 {#learning-objective}

名前上の同一性、部品制約、レコード述語、所属判定による入力処理、安定診断を1つの検証済みモデルで応用します。

## 時計から始める {#start-from-clock}

先に[はじめに](/Kakoi/ja/learn/getting-started/#first-program)を完了してください。`kakoi check` が成功すると何も表示せず、どちらの実行経路も `Saku 0` を表示します。予約モデルでは、同じ代入先中心の考え方を複数フィールドへ広げます。

## 予約をモデル化する {#model-a-reservation}

完全な[正しい予約ソース](https://github.com/Saku0512/Kakoi/blob/release/v0.3.0/examples/reservation.koi)は、識別子、テキスト、時刻、外部リクエストの形を分離します。

```kakoi
type RoomId is int;
type UserId is int;
type GuestName is string[len: 1..40, pattern: /[A-Za-z][A-Za-z ]*/];
type Minute is int[0..1440];
type Reservation is struct {
    room: RoomId;
    user: UserId;
    guest: GuestName;
    start: Minute;
    end: Minute;
} where { value.start < value.end };
```

`RoomId` と `UserId` はどちらも `int` でも別個の型です。`GuestName` はスカラー長と有界パターンを組み合わせます。各 `Minute` フィールドが1日の境界を先に検査し、その後 `Reservation` の述語が `start` と `end` を比較します。

別の `Request` レコードは、より広いフィールド型で外部入力を表します。`admit` は `raw in Reservation` を質問として使います。正しいリクエストは accepted 側へ進み、通常の不正入力は修正ポリシーを実行せず rejected 側へ進みます。

```console
$ kakoi run examples/reservation.koi --interpret
confirmed 101 7 Saku 540 600
accepted 101 7 Saku 540 600
rejected
rejected
```

1行目は直接の正しい構築、2行目は正しい外部形状のリクエストです。長さ0の区間と空の宿泊者名は、プログラムを停止せず所属判定で拒否されます。

## 拒否された区間を修正する {#correct-an-interval}

[拒否される逆順区間](https://github.com/Saku0512/Kakoi/blob/release/v0.3.0/examples/rejected/reservation-reversed.koi)は、`Reservation` へ `start: 600` と `end: 540` を直接書き込みます。各部品型は正しいものの、最後のレコード述語が false です。

```console
$ kakoi check examples/rejected/reservation-reversed.koi --diagnostic-format=json
ConstraintViolation
```

値を `start: 540, end: 600` に変更します。半開区間の滞在時間が正になり、`kakoi check` は何も表示せず成功します。`RoomId(...)` と `UserId(...)` は対応するフィールドに残してください。入れ替えると、区間とは別の `WrongType` になります。

## よくある間違い {#common-mistake}

逆順区間へポリシーを追加し、業務入力を暗黙に変えることで「修正」しないでください。逆順が不正入力、利用者向け検証、意図した正規化のどれかを決め、その境界を明示的にモデル化します。

## 練習 {#exercise}

1から8の `PartySize` と対応するリクエストフィールドを追加します。正しい2、不正な0の所属判定、不正値の直接構築を試し、各検査の前に分岐または診断を予想してください。

## 検証する範囲 {#verification-boundary}

ドキュメント検証器は、対応するコンパイラで正しいプログラムと拒否される JSON 検査を実行します。出力バイトと診断コード・範囲の動作を英語・日本語で比較し、現在のランタイム規則の下で検査済みプログラムを動かします。

これは対象例への根拠であり、Rust コンパイラ全体、LLVM への変換、ランタイム、生成された全実行ファイルの証明ではありません。候補コンパイラ範囲外の言語機能は Book で別に明記します。

## リファレンス {#reference}

[型と制約](/Kakoi/ja/reference/language/#types-and-constraints)、[静的検査](/Kakoi/ja/reference/language/#static-checking)、[診断ディレクトリ](/Kakoi/ja/diagnostics/)を参照してください。

## 次の章 {#next}

[次のステップ](/Kakoi/ja/learn/next-steps/)へ進み、Book、正確なリファレンス、ツール、適合記録、ロードマップを使い分けます。
