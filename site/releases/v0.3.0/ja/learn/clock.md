# 最初のプログラム

このレッスンは[はじめに](/Kakoi/ja/learn/getting-started/#first-program)へ移動しました。この互換ページでは、既存リンクのために元のソースと実行結果を引き続き確認できます。

## ソース {#source}

```text
type Hour is int[0..23] => wrap;
type Name is string[len: 1..16];

fn main() {
    let name: Name = "Saku";
    var hour: Hour = 23;
    hour += 1;
    print(name, hour);
}
```

`kakoi check examples/clock.koi` で検査し、`kakoi run examples/clock.koi --interpret` または `kakoi run examples/clock.koi -O0` で実行します。

## 実行結果 {#expected-result}

どちらの実行方法でも `Saku 0` が表示され、検査に成功したときは出力がありません。保守されているレッスンは[はじめに](/Kakoi/ja/learn/getting-started/#first-program)で続けてください。
