# webview 同梱物

図（Mermaid）と式（KaTeX）を、見えない WebView2 で描くための部品。ネットからは取らない。
`src/webview/assets.rs` が実行ファイルに埋め込み、使うときに `%LOCALAPPDATA%\jade-gpui\webview\site\<版>\` へ書き出す。

## 内訳

| ファイル | 出典 | 版 | ライセンス |
|---|---|---|---|
| `mermaid.min.js` | Electron 版 `renderer/vendor/mermaid.min.js`（`node_modules/mermaid/dist/mermaid.min.js` の写し） | Mermaid 11.17.2 | MIT（`LICENSE-mermaid`） |
| `katex.js` | Electron 版 `renderer/vendor/katex.js`（`build/katex-entry.js` を esbuild で束ねた ES Module） | KaTeX 0.16.47 | MIT（`LICENSE-katex`） |
| `katex/katex.min.css` | `node_modules/katex/dist/katex.min.css` | KaTeX 0.16.47 | MIT |
| `katex/fonts/*.woff2` | `node_modules/katex/dist/fonts/`（ブラウザが読む） | KaTeX 0.16.47 | MIT。フォントは SIL OFL 1.1 の KaTeX フォント |
| `katex/fonts/*.ttf` | 同上（resvg が読む。最初の式を描くときに読む） | KaTeX 0.16.47 | 同上 |
| `NOTICE-bundled.txt` | `tools/third-party-licenses.mjs bundled` が作ったもの。`mermaid.min.js` と `katex.js` に束ねてある npm の部品と、そのライセンス。exe には埋め込まず、配る物の `THIRD-PARTY-LICENSES.txt` に入る | - | 部品ごと |
| `page.html` | このリポジトリで書いたもの（W0 の検証のページが元） | - | - |

`.woff` は写さない（`katex.min.css` は woff2 を先に、無ければ ttf を探す）。

## 写し直す（Electron 版の版を上げたとき）

前提: Electron 版が `C:\projects\Jade` にある。別の場所なら `$jade` を直す。

```powershell
$jade = 'C:\projects\Jade'
$dst = 'apps\jade-gpui\assets\webview'
Copy-Item "$jade\renderer\vendor\mermaid.min.js", "$jade\renderer\vendor\katex.js" $dst -Force
Copy-Item "$jade\node_modules\katex\dist\katex.min.css" "$dst\katex" -Force
Remove-Item "$dst\katex\fonts\*" -Force
Copy-Item "$jade\node_modules\katex\dist\fonts\*" "$dst\katex\fonts" -Include *.woff2, *.ttf -Force
Copy-Item "$jade\node_modules\katex\LICENSE" "$dst\LICENSE-katex" -Force
Copy-Item "$jade\node_modules\mermaid\LICENSE" "$dst\LICENSE-mermaid" -Force
node tools\third-party-licenses.mjs bundled --electron $jade   # 束ねてある部品の一覧（NOTICE-bundled.txt）を作り直す
```

フォントの一覧は `src/webview/assets.rs` の `FILES` に書いてあるので、増減があれば合わせる。
`NOTICE-bundled.txt` を作り直していないと、道具のテスト（`tools\third-party-licenses.test.mjs`）が落ちる。
上の「版」の欄も書き直す。確認は `cargo test -p jade-gpui webview` と、
`cargo test -p jade-gpui -- --ignored webview_flowchart --nocapture`（実際に WebView2 で図を描く）。

## ロールバック

写し直しで図が描けなくなったら、`git checkout -- apps/jade-gpui/assets/webview` で戻す。
書き出し先のフォルダは中身を比べて直すので、消さなくてよい。

## 図を resvg で描くための手当て（`page.html` の `mermaidSvg`）

Electron 版（ブラウザ）の描画と違う所と、その理由。目で見る確認は `cargo test -p jade-gpui -- --ignored webview_gallery --nocapture`
（図の種類ごとに、明るい・暗い配色の PNG を `%TEMP%\jade-webview-gallery\` に出す）。

| 手当て | 理由 |
|---|---|
| `htmlLabels: false`（mindmap 以外） | resvg は `foreignObject` を描かない |
| mindmap だけ HTML のラベルで描かせ、組まれた位置を読んで `<text>` に置き換える（`foreignToText`） | mindmap は `htmlLabels: false` だと中心の円がラベルより小さく測られ、字がはみ出す（ブラウザでも同じ） |
| `<style>` の計算済みの値を各要素へ移す（`bake`） | resvg は CSS 変数・複雑なセレクタを読めない |
| 図を置く枠の `color` を Mermaid の文字色に固定（明: `#333`、暗: `#d3d3d3`） | ガントの目盛りなどの `stroke="currentColor"` が、ブラウザでは編集欄の文字色になる。固定しないと暗い配色で黒くつぶれる |
| 字体の先頭を `Yu Gothic UI` にする | 日本語の無いフォントが先頭だと、resvg が日本語入りのラベルの英字を等幅で描く |

直せないもの: 図の字体が編集欄の字体にならない（Electron 版は `fontFamily: 'inherit'`）。resvg が読めるのは Windows にあるフォントだけで、幅の測りをそろえるため。

## 式を resvg で描くための手当て（`page.html` の `mathSvg`・`domToSvg`）

KaTeX の HTML の出力を、ブラウザが置いた位置のまま SVG の `<text>`・線・`<svg>` に写す（`domToSvg`）。
見た目の確認は `cargo test -p jade-gpui -- --ignored webview_math_gallery --nocapture`
（式の種類ごとに、明るい・暗い配色の PNG を `%TEMP%\jade-math-gallery\` に出す。赤い細い線はベースライン）。

| 手当て | 理由 |
|---|---|
| 式の色は呼び出しの `color`（編集欄の文字色）で決める | Mermaid は明暗の 2 通りだが、式は Electron 版でも文字色に従う。`\color` は式の指定が優先される |
| 描く前に KaTeX のフォントを全部読む（`loadMathFonts`） | フォントは使われたときに読まれる。読む前に測ると、代わりのフォントの幅で位置が決まる |
| resvg に KaTeX の TTF を、斜体を付け直して登録する（`raster.rs`） | TTF は斜体の字体も OS/2 で「標準」と名乗り、resvg が立体の数字に斜体の字を選ぶ |
| 書き間違いは `throwOnError: false`。KaTeX の枠（`.katex-html`）が無いので、赤字の `<span class="katex-error">` を写す | Electron 版と同じ赤字 |
| `{ svg, baseline }` を返す。`baseline` は SVG の上端から文字のベースラインまで | 文の中に挟むとき、式のベースラインを行の文字のベースラインにそろえる |

確かめた式: `\frac`・`\sqrt`・`\sum`・`\int`・行列（`pmatrix`・`bmatrix`）・`\left( \right)`・`\color`・`\boxed`・`\text{日本語}`・
`cases`・`aligned`・`\xrightarrow`・`\underbrace`・`\mathbb` など・`\cancel`・`\binom`・`\lim`・書き間違い。崩れは無かった。

直せないもの:
- 書き間違いの赤字は KaTeX の色（`#cc0000`）で、暗い配色では濃い。字体は Electron 版（編集欄の字体）と違い、ブラウザの既定の字体
- `\text{日本語}` の字体は、ブラウザと resvg がそれぞれ選ぶ代わりの字体なので、幅が少し違うことがある（重なりは出なかった）

## HTML ブロックを撮るための手当て（`page.html` の `htmlShot`・`htmlClear`、`src/webview/sanitize.rs`）

本文の HTML ブロックは、Electron 版と同じ描き方（ブラウザが HTML を組む）で置き、要素の箱を `Page.captureScreenshot` で撮って画像にする（W0 の案 B）。
SVG は無いので、倍率が変わったら撮り直す。見た目の確認は `cargo test -p jade-gpui -- --ignored webview_html_gallery --nocapture`
（`%TEMP%\jade-html-gallery\` に PNG を出す。リンクは赤、`<summary>` は緑の細い枠で示す）。

| 手当て | 理由 |
|---|---|
| 置く前に `sanitize.rs`（ammonia）で無害化する | Electron 版の `sanitize.js`（DOMPurify の `forEditor`）と同じ規則。`<script>`・`on` 属性・`style`・`id`・`class`・`data-`・form 系・`<dialog>` などを入れない |
| 画像は Rust が `images/名前` のファイルを読み、`data:` URL にして渡す | ページはネットにつながない。外部の URL・`images/` 以外は `[画像: 説明]` にする。仮想ホスト名でフォルダを読ませる案は、ページを開いた後に割り当てを足しても効かなかったので採らなかった（WebView2 の割り当ては、最初の移動の前にしか効かない） |
| 地を透明にして撮る（`Emulation.setDefaultBackgroundColorOverride` と `body { background: transparent }`） | 編集欄の地の上に画像を重ねるため |
| `clip.scale` を、ページの `devicePixelRatio` で割る | 画面の拡大率が 100% でない窓では、画像の大きさが CSS px × scale × dpr になる。割らないと、頼んだ倍率より大きい画像になる |
| `captureBeyondViewport: true` | 窓（1600×1200）より高いブロックも切れずに撮る |
| `htmlShot` が、リンクと `<summary>` の箱の位置も返す | 画像の上で、リンクを開く・`<details>` を開け閉めするクリックを受けるため。閉じた `<details>` の中のリンクは返さない（見えないのに箱の位置は返ってくる） |
| `<details>` の開け閉めは、`flips`（書いたときと逆にするものの印）で渡す | 開け閉めを `Source` の鍵に入れ、撮り直す。32 個目まで |
| 色は `color`（文字色）と `dark`（リンクの色の明暗）だけで決める | 字体は `Yu Gothic UI`・14px・行の高さ 1.75 で固定。設定の「行間」は反映しない |

DOMPurify との違い（意図したもの）:
- `<svg>`・`<math>`・`<audio>`・`<video>`・`<picture>` は入れない（DOMPurify は入れる。描き方が違う・ネットにつながるため）。`<svg>` を書いても、中ごと消える
- 属性は、DOMPurify の既定のうち許す要素に意味のあるものだけ。`name`・`target`・`background`・`srcset` などは入れない。`rel` は入れる
- 出力の書き方（属性の順・自己閉じ・`open=""`・文字参照）は、実際の DOMPurify 3.4.17（Electron 版と同じ設定）と 37 例を突き合わせ、34 例が一字一句同じ。違う 3 例は、上の `<svg>`・`<math>`、`<audio>`・`<video>`、`name` 属性（`hidden` は同じ）

## 出力（HTML・PDF・印刷。W6）に使う所（`page.html` の `exportPieces`、`src/webview/output.rs`・`engine.rs`）

同じ WebView2 を、編集欄の図・式とは別の仕事にも使う。仕事は図の待ち行列とは別の待ち行列（`Shared::tasks`）に入れ、先に行う。
詳しい作りは `src/export.rs`（HTML の組み立て）と `src/app/export_ops.rs`（保存先の選び方・知らせ）。

| 仕事 | 作り方 |
|---|---|
| 図（Mermaid） | `mermaid.render` が作る SVG をそのまま HTML に埋め込む（明るい配色・字体は埋め込み先に従う。resvg 向けの手当て `bake`・`foreignToText` はしない）。構文の誤りは理由の 1 行を `<pre class="error">` に出す |
| 式（KaTeX） | `katex.renderToString` の `output: 'mathml'`（Electron 版と同じ。Chromium が描くので CSS もフォントも要らない）。1 回の呼び出しで、図と式をまとめて作る |
| PDF | 出力の文書は、描画のページとは別の WebView（同じ環境から作る。最初の PDF・印刷のときに作り、PDF を作ったら閉じる）で開き、`PrintToPdf` で一時ファイルに書いてから保存先へ移す。用紙は A4 縦・余白 0.4 インチ（1cm）・背景を印刷・ヘッダー/フッターなし（Electron 版 `main/files.js` の `printToPDF` と同じ） |
| 印刷 | 同じ文書のページで `ICoreWebView2_16::ShowPrintUI(SYSTEM)`。OS の印刷の画面が出る（`Microsoft Edge WebView2 - 印刷`）。画面が開いている間、WebView2 の仕事は止まる（図は画面を閉じるまで描けない）。文書のページは、画面を閉じる合図が取れないので、次の PDF・印刷かアプリの終了まで残す |

文書を開くときは、`site/export/doc.html` に書いて仮想ホスト名から読ませる（`NavigateToString` は 2MB までで、画像を埋め込むと超える）。
紙向けの HTML には CSP（`default-src 'none'; img-src data:; style-src 'unsafe-inline'; font-src data:`）を付け、本文の HTML がネットへつながないようにする。

目で見る確認: `cargo test -p jade-gpui -- --ignored webview_export --nocapture`（`%TEMP%\jade-export\out.html`・`out.pdf`）。
印刷の画面が出ることの確認: `cargo test -p jade-gpui -- --ignored webview_print_ui --nocapture`（画面を出して、閉じる）。
アプリや別のテストが同じユーザーデータのフォルダを使っていると、起動が待たされる。試すときは `LOCALAPPDATA` を別のフォルダにすると隔てられる。
