<section class="hero" id="hero">
<div class="home-inner hero-grid">
<div class="hero-copy">

# Kakoi

不正な状態を、見える形に。Kakoi は値の規則を型に置き、プログラム全体を通して追跡する静的型付き言語です。

<div class="hero-actions">

[はじめる](/Kakoi/ja/setup/){.button .primary} [Kakoi Bookを読む](/Kakoi/ja/learn/){.button .secondary}

</div>
</div>

<p class="hero-version"><a class="version-link" href="https://github.com/Saku0512/Kakoi/releases">コンパイラ v0.3.0</a><br><span>言語エディション v0.3.0</span></p>
</div>
</section>

<section class="why-kakoi" id="why-kakoi">
<div class="home-inner">

## なぜ Kakoi なのか {#why-kakoi-title}

<div class="why-grid">
<article class="why-item">

### 正しい状態を型に置く

範囲、文字集合、文字列規則、配列、フィールド間の関係を、それが説明する値のそばに定義します。
</article>
<article class="why-item">

### 境界の動作を明示する

厳格な拒否、`clamp`、`wrap`、`bounce`を選べます。型が保存できる値と失敗した書き込みの扱いを示します。
</article>
<article class="why-item">

### 対応できない書き込みを早く見つける

コンパイラが分岐を通る値の候補を追跡し、代入先の安全性を証明できない箇所を報告します。
</article>
</div>
</div>
</section>

<section class="model-example" id="model-example">
<div class="home-inner model-grid">
<div>

## 型のモデルを見る

`Hour` が受け入れる値は0から23です。23に1を足しても不正な値は残りません。宣言した `wrap` ポリシーが0を保存します。

[このプログラムから始める](/Kakoi/ja/learn/getting-started/#first-program){.text-link}
</div>

```kakoi
type Hour is int[0..23] => wrap;

fn main() {
    var hour: Hour = 23;
    hour += 1;
    print(hour);  // 0
}
```
</div>
</section>

<section class="paths" id="choose-a-path">
<div class="home-inner">

## 目的から選ぶ {#choose-a-path-title}

<section class="path-grid">
<article class="path-item">

### インストール

対応する環境を準備し、ツールチェーン全体を検査します。

[Kakoiを導入する](/Kakoi/ja/setup/)
</article>
<article class="path-item">

### 学ぶ

設計思想から制約付きプログラムまで、Kakoi Bookを順番に読みます。

[Kakoi Bookを読む](/Kakoi/ja/learn/)
</article>
<article class="path-item">

### 言語

型のモデル、境界動作、実装上の制限を一覧します。

[言語を知る](/Kakoi/ja/language/)
</article>
<article class="path-item">

### リファレンス

言語、コンパイラ、CLI、診断の正確な動作を調べます。

[リファレンスを開く](/Kakoi/ja/reference/)
</article>
</section>
</div>
</section>

<section class="explore" id="explore-kakoi">
<div class="home-inner">

## Kakoiを探索する {#explore-kakoi-title}

<div class="explore-grid">
<article><h3>制約のモデル化</h3><p>スカラー、配列、レコード、enum、述語から名前付きの領域を組み立てます。</p></article>
<article><h3>決定的な検査</h3><p>対象環境、ロケール、最適化レベルによらない、文書化された検査モデルを使います。</p></article>
<article><h3>2つの実行方式</h3><p>検査済みプログラムを解釈するか、LLVMを通してネイティブ成果物にコンパイルします。</p></article>
<article><h3>有限集合と抽選</h3><p>有限領域を列挙し、明示したシードでランダムな選択を再現します。</p></article>
</div>
</div>
</section>
