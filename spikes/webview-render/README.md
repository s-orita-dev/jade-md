# webview-render（W0）

見えない WebView2 で Mermaid の図と KaTeX の式を描き、GPUI の窓に出せるかを確かめる、使い捨ての検証。
[docs/superset-plan.md](../../docs/superset-plan.md) の単位 W0 にあたる。コードは W1 に持ち込まない。

## 結論

**WebView2 を使う方針を推す。** 図と式は、WebView2 で SVG にし、resvg で画像にする（下の案 A）。
HTML ブロックは同じ WebView2 で描いて撮る（案 B）。PDF は同じ WebView2 の PrintToPdf で作る。
WebView2 は、図か式を含むメモを初めて開いたときに起こす。Electron 版も Mermaid を同じく遅れて読み込む。

理由は 3 つ。

1. HTML ブロック（W4）と PDF（W6）は、Rust だけでは作れない。そのため、WebView2 はどのみち要る。
2. Electron 版が同梱する Mermaid 11.17.2 と KaTeX 0.16.47 を、そのまま動かせる。図の種類と配置が Electron 版と同じになる。Rust の Mermaid の実装（案 C）は、配置と色が Electron 版と違う。
3. 費用は小さい。起動は 0.34 秒で、裏のスレッドで済む。図 1 つは 45ms 程度で、WebView2 のメモリは 211MB（プライベート）である。

## できたこと

- 見えない WebView2 を専用のスレッドで起こし、DevTools の `Runtime.evaluate` で JS を呼んで、SVG の文字列を受け取った。
- Mermaid（flowchart、sequence）と KaTeX（積分・分数・根号、総和・行列）を SVG にし、resvg で PNG にして、GPUI 0.2.2 の窓に出した。窓の画像は [evidence/window.png](evidence/window.png)。
- 同じ WebView2 の PrintToPdf で PDF を 1 枚作った（[evidence/sample.pdf](evidence/sample.pdf)）。日本語の本文、図、式が入り、字は選べる。
- 比べる案として、Rust だけで描く crate を 3 つ試した。図は merman 0.11 と mermaid-rs-renderer 0.3、式は latex-rust 3.0。

![GPUI の窓](evidence/window.png)

## 3 つの案

| 案 | 作り方 | 見た目 |
|---|---|---|
| A | WebView2 で SVG にし、resvg で画像にする。図はラベルを `<text>` にし、CSS を各要素の style に移す。式は KaTeX の HTML の出力を、置かれた位置から SVG に写す | Electron 版とほぼ同じ。式は KaTeX のフォントで描くので、MathML で描く Electron 版より KaTeX らしい |
| B | WebView2 に Electron 版と同じ描き方で置き、`Page.captureScreenshot` で撮る | Electron 版と同じ（同じ Chromium で同じ描き方をする） |
| C | Rust の crate で SVG にし、resvg で画像にする | 式（latex-rust）はきれい。図は配置、色、改行が Mermaid と違う |

## 測った数

環境: Windows 11、WebView2 Runtime 158.0.4370.45、release ビルド、CPU 16 コア。
別のプロセス（llama-server）が CPU を 40% ほど使っていた。止められないので、そのまま測った。
画像は 2 倍の解像度で作った。

### 時間（5 回起動した中央値、かっこは 5 回の最小と最大）

各回の中では、温まった後に 20 回（B は 10 回）繰り返し、その中央値を取った。

| 項目 | 時間 |
|---|---|
| WebView2 を起こす（合計） | 342ms（317〜397） |
| 　うちコントローラーを作る | 215ms（193〜240） |
| 　うちページを読む（mermaid.min.js 3.5MB を含む） | 105ms（102〜131） |
| resvg のフォントを読む（一度だけ） | 89ms（83〜95） |
| JS を 1 回呼ぶだけ（呼び出しの下限） | 0.2ms |

| 図・式 | A: SVG にする | A: resvg | A: 初回 | B: 置いて撮る | C: SVG にする |
|---|---|---|---|---|---|
| flowchart（日本語、6 ノード） | 19.0ms（17.3〜24.7） | 24.8ms（23.4〜28.7） | 58ms | 46.0ms | merman 0.5ms、mermaid-rs-renderer 24ms |
| sequence | 7.5ms（7.1〜9.4） | 16.4ms（16.0〜21.2） | 28ms | 28.2ms | merman 0.3ms、mermaid-rs-renderer 0.2ms |
| 数式 1 | 2.4ms（2.1〜3.2） | 6.3ms（5.5〜7.7） | 8ms | 12.4ms | latex-rust 0.2ms |
| 数式 2 | 3.1ms（2.8〜3.8） | 9.7ms（8.7〜11.4） | 5ms | 12.6ms | latex-rust 0.3ms |

| PDF | 時間 |
|---|---|
| ページを読み、図と式を描く | 137ms（130〜146） |
| PrintToPdf | 113ms（111〜140） |

### メモリ（1 回だけ測った。全部を描いた後、窓を開いたまま）

| プロセス | ワーキングセット | プライベート |
|---|---|---|
| msedgewebview2（browser） | 126MB | 41MB |
| msedgewebview2（renderer） | 213MB | 126MB |
| msedgewebview2（gpu-process） | 63MB | 21MB |
| msedgewebview2（utility 2 つと crashpad） | 71MB | 23MB |
| **WebView2 の合計（6 プロセス）** | 473MB | **211MB** |

ワーキングセットの合計は、プロセス間で共有する DLL を重ねて数えるので、実際より大きい。増える量の目安はプライベートの合計である。
Electron 版のメモリとは、まだ比べていない（V3 で測る）。

### 数の読み方

- **resvg の時間は、ほとんどが SVG を読む部分である。** flowchart の 24.8ms の内訳は、読むのが 19.7ms、描くのが 1.9ms、PNG にするのが 1.2ms。読む部分で字の形を作り、421 個の Windows のフォントから字を探す。W1 では、使うフォントだけを fontdb に入れれば縮むはずである（まだ試していない）。
- **A の「SVG にする」は、Mermaid の配置の計算と、CSS を移す処理である。** DevTools を 1 往復するのは 0.2ms なので、呼び出しの費用は無視できる。
- **merman の 0.5ms は、結果の使い回しではない。** 毎回ちがう注釈をコードに足しても、同じ時間だった。
- **1 つの図の、依頼から画像までは 45ms 程度（A）である。** 図を 50 個含むメモを順に描くと 2 秒を超える。W1 では、描いた結果を取っておく仕組みと、見えている図から描く順番が要る。

## 案ごとの良し悪し

| | A: WebView2 → SVG → resvg | B: WebView2 のスクリーンショット | C: Rust だけ |
|---|---|---|---|
| Electron 版との同じさ | 図はほぼ同じ。式は KaTeX のフォントで描く | 同じ | 式は良い。図は配置と色が違う。図の種類も Mermaid 11 より少ない |
| 拡大したとき | SVG を持つので、WebView2 を使わずに描き直せる | 撮り直しが要る | SVG を持つので描き直せる |
| HTML ブロック | 描けない | 描ける | 描けない |
| PDF | 同じ WebView2 で作れる | 同じ | 作れない |
| 速さ（図 1 つ） | 45ms | 46ms | 0.3〜24ms |
| 起動とメモリ | 0.34 秒、211MB | 同じ | 要らない |
| 壊れやすさ | CSS を移す処理と、KaTeX の位置を写す処理を、自前で持つ | 少ない | crate の版が若い（merman 0.11、latex-rust 3.0） |

## 推す案と理由

WebView2 を使い、図と式は A、HTML ブロックは B、PDF は PrintToPdf にする。

- HTML ブロックと PDF には、どのみち WebView2 が要る。WebView2 を起こすなら、図にも同じものを使うのが、Electron 版と同じ見た目への近道である。
- 図と式に A を使うのは、SVG を持てるからである。拡大や窓の大きさが変わっても、resvg で描き直すだけで済み、WebView2 を呼ばない。
- 式だけは、C の latex-rust も十分な品質だった。WebView2 を起こさずに済むので、式しかないメモの表示を速くできる。ただし、KaTeX と字形が違い、Electron 版と見た目がそろわない。W3 で、どちらにするかを決める。

## W1 に持ち込む事実

検証で分かった落とし穴。どれも、直さないと動かないか、大きく遅くなる。

| 事実 | 直し方 |
|---|---|
| 仮想ホスト名を `*.local` にすると、部品を読むたびに mDNS の名前解決を待ち、約 2 秒遅れる | `*.example` のような名前にする |
| コントローラーを `IsVisible=false` にすると、`Page.captureScreenshot` が E_INVALIDARG で失敗する | コントローラーは見える状態にし、親の窓を表示しない |
| 表示しない窓では、GPU の合成がフレームを出さず、スクリーンショットが 1 回 1.1〜1.6 秒かかる。窓を画面外に表示しても、ブラウザの間引きを止める引数を付けても、変わらなかった | `--disable-gpu` で起こす（12〜46ms になる） |
| resvg は `foreignObject` を描かない。Mermaid の既定のラベルは `foreignObject` である | Mermaid を `htmlLabels: false` で描く |
| resvg は CSS 変数や複雑なセレクタを読めない | ブラウザが計算した値を、各要素の style に移す |
| KaTeX の TTF は、斜体の字体も OS/2 で「標準」と名乗る。ブラウザは katex.css の `@font-face` で斜体と知る | fontdb に入れるとき、斜体を付け直す |
| KaTeX のフォントは使うときに読まれる。読む前に測ると、代わりのフォントの幅で位置が決まる | 起こしたときに全フォントを読む |
| フォントの並びの先頭に日本語の無いフォント（Segoe UI）を置くと、resvg は日本語を含むラベルの英字を等幅の字体で描く。merman の出力でも同じことが起きた | 日本語のあるフォント（Yu Gothic UI）を先頭に置く |
| コントローラーを閉じずにプロセスを終えると、msedgewebview2.exe が残り、次の起動が 0x800700AA で失敗する | 終わる前に `Close()` を呼ぶ |

## 動かす

前提: Electron 版が `C:\projects\Jade` にある（別の場所なら環境変数 `JADE_ELECTRON_DIR`）。WebView2 Runtime が入っている（Windows 11 には最初から入っている）。

```powershell
cd spikes\webview-render
cargo build --release
.\target\release\webview-render.exe            # 窓を出す
.\measure.ps1 -Runs 5                          # 窓を出さずに 5 回測る（out\runs\）
.\measure.ps1 -Window                          # 窓を出してメモリを測り、画像を撮る（画面の鍵を取る）
```

結果は `out\`（git の外）に出る。`metrics.json` が時間、`memory.json` がメモリ、`*.svg` と `*.png` が各案の出力である。

比べるための環境変数:

- `SPIKE_BROWSER_ARGS`: Chromium に渡す引数（既定は `--disable-gpu`。空にすると GPU を使う）
- `SPIKE_HIDDEN=1`: コントローラーを `IsVisible=false` にする
- `SPIKE_OFFSCREEN=1`: 親の窓を画面外に表示する
- `SPIKE_DEBUG=1`: ページの読み込みの内訳を出す

## 確かめていないこと

- 暗いテーマでの見た目。Mermaid の `theme: 'dark'` は試していない。
- 再起動した直後の、最初の起動の時間。一度だけ、コントローラーを作るのに 915ms かかった（そのときは `.local` の遅れもあった）。
- Mermaid の他の図（class、state、gantt など）と、`\color` や `\boxed` などの式。案 A の、KaTeX の位置を写す処理が対応するかは見ていない。
- 4K の画面や、拡大率が 100% でない画面での見え方。
