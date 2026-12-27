# 最初のプログラム

時計は `.koi` の完全なプログラムです。`Hour` 型では 23 を超える値を書き込むと 0 に戻ります。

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

元のファイルは [examples/clock.koi](https://github.com/Saku0512/Kakoi/blob/release/v0.3.0/examples/clock.koi) です。ソースからコンパイラを導入したら、リポジトリのルートで実行してください。

```sh
kakoi check examples/clock.koi
kakoi run examples/clock.koi --interpret
kakoi run examples/clock.koi -O0
```

## 実行結果 {#expected-result}

どちらの実行でも `Saku 0` が表示されます。`check` が成功すると出力はありません。次は[予約チュートリアル](/Kakoi/ja/learn/reservation/)で正しいレコードを作り、拒否された区間を修正します。
