# 見出し 1

本文の段落です。**太字** と *斜体* と ~~取り消し~~ と `コード`。
次の行（改行はそのまま改行に）。
行末に空白 2 つ  
の改行。

## 見出し 2

- 箇条書き
- 入れ子
  - 子の項目
- [ ] 未チェック
- [x] 済み

1. 一つ目
2. 二つ目

| 左 | 中 | 右 |
| :--- | :---: | ---: |
| a | b | c |
| `x|y` | **強** | [リンク](https://example.com) |

> 引用の段落
> 続き

> [!TIP] 覚え書き
> コールアウトの本文

> [!NOTE]-
> 閉じるコールアウト

```js
const a = "<b>";
```

---

リンク [Jade](https://example.com "題") と自動の https://example.com/path と <https://example.org> と www.example.net。
[[メモ|別名]] と [[手順#節]] と #タグ と #tag/sub。
![図](images/ない.png) と ![別](./assets/b.png)
メール foo.bar+x@example.co.jp と (https://example.com/a_(b)) と https://example.com/x. と WWW.Example.com/p!
[リンクの中](https://example.com) と http://リンク.example/日本語#節 と `https://コードの中.example`

脚注の参照[^a] と、もう一つ[^long] と、もう一度[^a]。

[^a]: 脚注の説明 **太字**
[^long]: 長い説明
  2 行目に続く

<div class="box" onclick="x()"><b>HTML</b> の<script>alert(1)</script>ブロック</div>

<svg width="20" height="20" viewBox="0 0 20 20"><circle cx="10" cy="10" r="8" fill="#23876a"/><script>alert(2)</script></svg>

<math><mi>x</mi><mo>=</mo><mn>1</mn></math>

エスケープ \*星\* と &amp; と &lt;タグ&gt; と 5 < 6。

見出しの下線
---
