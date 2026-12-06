# E2E テスト

release 版の jade-gpui を、ウィンドウを出さずに起動し、キー・文字・マウスの入力をアプリの中から流して、状態・描いた結果・ディスクのファイルで合否を決めます。ユーザーの画面・キーボード・マウス・クリップボードは使わず、画面の鍵（`%TEMP%\jade-verify-screen.lock`）も取らないので、ユーザーが同じ PC で作業していても回せます。関門 ②（`tools\gate.ps1 -Stage review`）と ④ が回します。

ケースは、Electron 版の E2E（`C:\projects\Jade\test\e2e\*.test.js`、443 件）を 1 件ずつ書き起こしたものです。突き合わせの表は `docs\parity-e2e.tsv`、仕組みを決めた理由と測った時間は `docs\e2e-design.md` にあります。

## 回し方

```powershell
cargo build --release -p jade-gpui
powershell -NoProfile -File tools\e2e\run.ps1
```

| 指定 | すること |
|---|---|
| `-Case 新規,検索` | 名前に語を含むケースだけを回す（カンマで並べると、どれかを含むもの） |
| `-File editing,sidebar` | ケースのファイル（`cases\<名前>.test.mjs`）で選ぶ |
| `-Break` | 期待の値をわざと外す（下の `X`）。落ちると分かっている印の無いケースが、すべて落ちれば正しい（終了コード 0）。落ちなかったケースの名前を出す |
| `-Jobs 8` | 同時に回すファイルの数。既定は論理コア数の半分（2〜8） |
| `-Repeat 10` | 続けて何回も回す。1 回目で通るかを確かめるときに使う（やり直しの仕組みはありません） |
| `-Failed` | 前の回に落ちたケースのあるファイルだけを、まるごと回し直す。前の回の記録は `%TEMP%\jade-e2e-rerun-<作業ツリーの印>.json`（作業ツリーごと）。ケースは前のケースの状態に頼ることがあるので、落ちたケースだけでなくファイルごと回す。`-Case`・`-File` とは一緒に使えない。通っても、全部が通ったことにはならない |

- `-Case`・`-File` で 1 件も選ばれなければ、終了コード 1 です（名前の書き間違いで「通った」ことにしないため）。`-File` の名前が 1 つでもどのファイルにも当たらない・`-Case` の語が 1 つでもどのケースにも当たらないときも、ほかが当たっていても落とします。引数の読み方は `tools\e2e-run.test.mjs` が確かめます。
- アプリが落ちた（panic）・ひとりでに終わったケースは、確かめが全部通っても NG です（`withApp` の終わり、`describe` の `after` の `app.kill()`、`app.close()` が見ます）。
  わざと panic を起こして（アプリが受け止めて）記録を見るケースは、`App.launch({ allowPanics: true })` にします（errorlog）。errors.log の panic の行では NG にせず、終了コードではふだんどおり NG にします。
- 起動に失敗したときは、アプリが生きていたかと、起動の経過（`main.rs` の `trace_startup`。`JADE_STARTUP_TRACE`）を添えます。アプリは、命令の受け付けを始めたときと、1 秒を超えた命令を、標準エラー（アプリの出力）に書きます。

- 1 ケースごとに 1 行出します。`OK`（通った）、`NG`（落ちた。待っていた条件と最後の状態を添える）、`既知`（落ちると分かっている印のケースが、分かっている所で落ちた）、`--`（飛ばした）のどれかです。NG があれば終了コード 1 です。
- 中身は `run.mjs` です。`node tools\e2e\run.mjs --case 新規 --break` のように直接も回せます。
- **全部の回し**（`-Case`・`-File` を付けない。関門の E2E）は、PC 全体の枠（`%TEMP%\jade-e2e-run.lock.0〜1`。`JADE_E2E_RUN_SLOTS` で変えられる）を取ってから回します。字の突き合わせ（`tools\parity-text`）も同じ枠を使います。埋まっていれば空くまで待ち、60 秒ごとに、どのプロセスが・何の回しで・何秒持っているかを出します。90 分待っても空かなければ落とします。持ち主のプロセスが終わった枠は外します。
- **起動の鍵**（`%TEMP%\jade-e2e-start.lock.0〜2`）は、アプリが命令を受け付けるまでの間だけ持ちます。持ち主が終わった・90 秒を超えて持った・持ち主が書かれないまま 10 秒たった鍵は外します。待つのは 300 秒までで、30 秒ごとに持ち主を出します。
- **止まりの見張り**: 回し全体で 10 分（`JADE_E2E_STALL_MS`）どのファイルからも知らせが来なければ、終わりの知らせの来ていないファイル（最後に始まったケースと、その時刻）と、起動の鍵・全部の回しの枠の持ち主を出して、回しを止めて落とします（黙って待ち続けない）。ファイルごとには見ません: node:test は、通った・落ちた・ファイルの終わりの知らせを、前のファイルが終わるまでためてから出すので、ファイルごとの「終わったか」は、その時には分からないためです。
- **時間切れの見立て**: 命令の返事が無い・待ちきれないときは、アプリが生きているか・最後の返事からの時間・1 秒の間にアプリが使った CPU・PC の CPU を添え、「重くて間に合わなかった」「返事をしなくなった（固まった）」「PC の CPU が埋まっていて分けられない」「返事はしている（待った状態にならなかった）」のどれかを書きます。
- **単独で落ちるケースの洗い出し**: `node tools\e2e\isolate.mjs [--file 名前]` は、ファイルをまるごと回して通ったケースを 1 件ずつ単独で回し、単独では落ちる（前のケースの状態に頼る）ケースを並べます。全部を回すと重いので、PC が空いているときに。
- 一時フォルダ（`%TEMP%\jade-e2e-*`）は、ケースが終わると消します。残して調べたいときは、環境変数 `JADE_E2E_KEEP=1` を付けて回します。

## しくみ

```mermaid
sequenceDiagram
  participant C as ケース（cases/*.test.mjs）
  participant L as lib.mjs（App）
  participant A as jade-gpui.exe（JADE_E2E=1）
  C->>L: App.launch({ files })
  L->>A: 一時フォルダの Vault と APPDATA で起動（窓は隠したまま）
  C->>L: app.key('Ctrl+I') / app.type('文字') / app.click('row:memo:vault/a.md')
  L->>A: 標準入力に 1 行の JSON（{"id":1,"cmd":"key","keys":"ctrl-i"}）
  A->>A: GPUI の窓へ入力を流し、描き直しを 1 回待つ
  A->>L: 標準出力に「@e2e {"id":1,"ok":true}」
  C->>L: app.waitFor((s) => 条件)
  L->>A: state を繰り返し聞く（20ms ごと）
```

- アプリの側は `apps\jade-gpui\src\app\e2e\` です。環境変数 `JADE_E2E` が `1` のときだけ動き、無ければ何もしません。E2E のときは、次が変わります: ウィンドウを出さない（覚えた位置と大きさ、無ければ真ん中の 1280×800 のまま隠して開く）・トレイとどのアプリの上でも効くキーを作らない・更新の確認をしない・画面の動き（motion）を付けない・OS のクリップボードを使わない・ユーザーの PC に出る操作（ごみ箱・選ぶ画面・外で開く・2 つ目の起動の合図で窓を出す）をケースの一時フォルダへ向けるか記録する（`apps\jade-gpui\src\e2e_outside.rs`）。APPDATA がユーザーのフォルダのままなら、起動しません（終了コード 2）。
- 窓の倍率は、PC のモニター（数・主のモニター・倍率）によらず 1.25 です（`JADE_E2E_SCALE`。lib.mjs の E2E_SCALE。GPUI の `e2e_scale_override`。モニターの倍率が変わった知らせも無視する）。ケースの期待（1 画素＝0.8px の許し幅・字の量）は、この倍率で測ってあります。100% の画面での見え方を確かめるときは、`JADE_E2E_SCALE=1` を付けて回します。2026-12-02 に、モニターを 1 台外して主のモニターが 125% から 100% になり、同じビルドの E2E が 6 件落ちたため。字の突き合わせの Electron 版も、`--force-device-scale-factor=1.25` で同じ倍率にします。
- 隠したウィンドウも、見えるウィンドウと同じく vsync ごと（60Hz なら 16ms ごと）に描きます。命令のときだけ描くのではありません。動きの間は毎コマ描きます（状態の `frames` で数えられる）。
- 状態の多くはアプリの中身から作り、押す所の枠・描いた字・画素は最後に描いた画から読みます。ほかのアプリの書き換えの直後などは、中身が画より先に進むので、描いた画を読む命令と押す所の名前で入力する命令（state・bounds・elements・painted・pixels・click・mouse・wheel・scroll）は、描き直しが残っていれば 1 回描かせてから読みます（人も、描かれた画を見てから押す）。押す所の名前で押す命令（click・wheel・scroll）は、動いている間（描き直しか次のコマを待っている間）は、枠が続く 4 コマで同じになるまで待ってから押します（動きの終わりは、位置が画素にそろって 2 コマ同じになった後に、最後の 1 画素だけ動くことがある）（Playwright の「動いていない」の待ち）。click は押した点を返します。
- GPUI の側（`vendor\gpui\src\e2e.rs`）が、隠したウィンドウを描く口、IME で確定した文字を入れる口、描いた四角・字・下線と `.id(...)` の付いた要素の枠を読む口を持ちます（`vendor\gpui\JADE.md`）。
- ケースごとに `App.launch` が一時フォルダを作り、Vault と APPDATA（`%APPDATA%\jade-gpui` にあたる所）をそこに置きます。実 Vault と `%APPDATA%\Jade` には触りません。
- 時計は本物です。お知らせが消える・自動保存などは、実際の時間だけ待ちます（早送りはできません）。

## 見られるもの

| 見るもの | 関数 | Electron 版のケースの書き方 |
|---|---|---|
| 状態（フォーカス・タブ・本文・一覧・お知らせ・確認の画面・パレットなど） | `await app.state()`・`app.waitFor((s) => 条件)` | `app.run(() => document....)`・`app.waitFor(() => ...)` |
| 画面に出ているか・どこにあるか | `app.shown('#memo-list')`・`app.target('#fav-3')`（`{ x, y, w, h }`） | `getBoundingClientRect()`・`hidden` |
| 色と寸法（描いた結果） | `app.painted('#tab-l-0')`（`{ quads, glyphs, underlines }`。色は `#rrggbbaa`） | `getComputedStyle(...)` |
| ディスクのファイル | `app.file('a.md')`・`app.exists(...)`・`app.waitFile(...)`・`app.appFile('ui-state.json')` | `app.file(...)`・`fs` |
| 起動し直した後 | `app.restart()`（ウィンドウの × と同じ道で閉じて、同じ Vault と APPDATA で起動し直す） | `app.restart()` |
| 描いた画面の画素 | `app.pixels('#…')`・`app.pixels({ x, y, w, h })`（表示する前の画を写し取る。`at(x, y)` で `#rrggbbaa`。`data` は R・G・B・A の並び） | `Page.captureScreenshot`・`capturePage` |
| 影・パス（切り口の三角など）・色つきの絵（画像・絵文字）・字の書体 | `app.painted('#…')` の `shadows`・`paths`・`images`、四角の `border_style`（solid・dashed・dotted）、字の `font`（`{ family, weight, italic, size, text }`。size は論理ピクセル。text はその字の文字で、行として描いた字だけが持つ） | `getComputedStyle` の `box-shadow`・`font-weight`・`font-style` |
| 描いた回数・SVG を画素にした回数 | 状態の `frames`・`svg_renders` | Tracing の `Paint` |
| 既定のアプリ・ブラウザ・エクスプローラーで開いたもの | `app.outside()`（開かずに記録したもの `[{ kind: 'open'・'url'・'reveal'・'show', target }]`） | `app.openedUrls()` |
| 条件が後から崩れないこと（「一度だけ」「出ない」） | `app.holds((s) => 条件, { ms })`（`waitFor` は満たした時点で返るので、後から 2 件目が出ても気づかない） | ― |
| クリップボード | `app.clipboard()`・`app.setClipboard('文字')` | `app.copy()`・`withClipboard` |
| 削除したもの（ごみ箱） | `app.trashed()`（E2E のごみ箱に入っている名前） | ― |
| ファイル・フォルダを選ぶ画面 | `app.pick([パス], null, …)` で答えを前もって並べる。`app.picks()` で出した画面。保存先の画面に答えを並べなければ `app.exportDir` に書く | `KM_TEST_PICK_DIRS`・`app.exportDir` |

状態の項目（`s.`）:

| 項目 | 中身 |
|---|---|
| `ready` | 一覧の読み込みが済んだか |
| `focus` | `search`・`quick`・`editor`・`other` |
| `modal` | 上に出ている画面の名前（`app/focus.rs` の `top_modal`） |
| `tabs` | `[{ file, dirty, pinned, preview, active }]` |
| `doc` | 開いているメモ `{ file, title, dirty, locked, text, selection }`。`selection` は UTF-16 の `[anchor, head]` |
| `memos` | 読み込んだメモ `[{ file, title }]`（Electron 版の `state.memos`） |
| `rows` | 一覧の行（`dir:仮想パス`・`memo:仮想パス`） |
| `search`・`quick` | 検索の欄・Ctrl+P とパレットの欄の文字（パレットは `>` で始まる） |
| `notice`・`notices` | 今のお知らせと、起動してから出たお知らせの全部（アプリがお知らせを出した順。次のお知らせに 1 コマより速く替わって画面に描かれなかったものも入る） |
| `ask` | 確認の画面 `{ message, buttons }` |
| `settings`・`tree_input`・`focus_folder`・`theme`・`scale`・`clipboard`・`active` | 設定画面の頁・一覧の名前の欄・選択中のフォルダ・テーマ・倍率・クリップボードの文字・ウィンドウが active か |
| `viewport`・`window_bounds` | ウィンドウの中の大きさ `[幅, 高さ]`（`app.resize` で変える）と、ウィンドウの位置と大きさ `{ x, y, w, h, maximized }`（覚えて次の起動で戻すもの） |
| `frames`・`svg_renders` | 起動してから描いた回数と、SVG を画素にした回数（アイコンも含む） |
| `picks` | 出したファイル・フォルダを選ぶ画面（出した順）。`{ kind: 'open', folders, multiple, filter, ok_label }` か `{ kind: 'save', dir, name }` |
| `targets` | `e2e::target` で名前を付けた、押せる所の枠（下の「押す所の名前」） |
| `palette` | パレットの候補 `{ items: [{ t, recent }], cursor }`（`areas/palette.rs`） |
| `sidebar` | お気に入りの欄 `{ favorites: [{ file, title }] }`（`areas/sidebar.rs`） |
| `share` | `{ sharing, scope }`（`areas/share.rs`） |
| ほかの領域の段 | `editing`・`lock`・`viewer`・`shape` など。中身は、その領域の `areas/<名前>.rs` の state の説明にある |

## 押す所の名前

`app.click(名前)`・`app.target(名前)`・`app.shown(名前)`・`app.painted(名前)` の名前は 2 種類です。

- `#` で始まる名前は、描画のコードで `.id(...)` を付けた要素です（`#memo-list`・`#tab-l-0`・`#fav-3`。名前と番号の id は `名前-番号`）。同じ id がいくつもあるときは `#親/子` で親の id も見ます。アプリに手を入れずに使えるので、まずこちらを探します。`await app.elements('tab')` で、描いた要素の id・親からの並び・枠の一覧が出ます。
- `#` の無い名前は、アプリが `e2e::target(|| 名前)` で付けた名前です。今あるのは、題の欄（`title`）、一覧の行（`row:dir:vault/a`・`row:memo:vault/a.md`）、右クリックのメニューの項目（`menu:名前を変更` など）、確認の画面のボタン（`ask:…`）、お知らせのボタン（`notice:元に戻す` など）です。id の無い要素や、id が番号だけで見分けにくい要素に足します（親は relative にする）。

## Electron 版のケースを 1 件書き起こす

例は、`editing.test.js` の「Ctrl+I: 太字の文字に押すと太字＋斜体になり、太字は外れない」です（`cases\editing.test.mjs`）。

1. `docs\parity-e2e.tsv` で、その行の状態とメモを読みます。`none` なら、jade-rs の動きが違うので、下の「落ちると分かっている印」を付けます。
2. Electron 版のファイルと同じ名前で、`cases\<名前>.test.mjs` を作ります（無ければ）。`describe` と `it` の名前は、Electron 版の文字のまま写します。表の「ケース」の列は `describe の名前 › it の名前` で、ここが同じでないと突き合わせのツールが見つけられません。
3. `before` で起動します。`App.launch` の指定は Electron 版とほぼ同じです（`files`・`prefs`・`uiState`・`beforeStart`・`env`・`motion`）。ルートの名前は既定で `vault` なので、仮想パスも Electron 版と同じ `vault/a.md` になります。`after` では `app?.kill()` で止めます。
4. 本体を写します。Electron 版の lib.js の関数は、次のとおり置き換えます。

   | Electron 版 | jade-rs |
   |---|---|
   | `app.key('Ctrl+Shift+P')`・`app.type('文字')`・`app.keyText('abc')` | 同じ |
   | `app.openMemo('題')` | 同じ（一覧の行を押して、仮開きのタブで開く）。Ctrl+P で開くのは `app.quickOpen` |
   | `app.setDoc(text, pos)`・`app.select(from, to)`・`app.doc()` | 同じ（位置は UTF-16） |
   | `app.command('名前')`・`app.answer('ボタン')` | 同じ |
   | `app.click('#list li.memo...')` | `app.click('row:memo:vault/a.md')`・`app.click('#fav-3')` |
   | `app.run(() => document.querySelector(...))` | `(await app.state()).…`・`app.shown('#…')`・`app.painted('#…')` |
   | `getComputedStyle(el).color` | `(await app.painted('#…')).glyphs[0].color` |
   | `app.write('a.md', text)`・`app.file('a.md')` | 同じ |
   | `app.restart()`・`app.close({ keep: true })` → `app.start()` | 同じ |
   | `Emulation.setDeviceMetricsOverride({ width, height })` | `app.resize(w, h)`（戻すときは `app.resize(...app.viewport0)`） |
   | `Input.dispatchMouseEvent({ type: 'mouseWheel', deltaY: 120 })` | `app.wheel('#…', 1)`（1 目盛り。Windows と同じ形で送る）。量をピクセルで渡すのは `app.scroll` |
   | `app.openedUrls()` | `app.outside()` |
   | 起動の待ち（フォルダを開いていない初回起動など） | `beforeStart: (a) => (a.readyWhen = (s) => 条件)`（既定は一覧の読み込みが済むまで） |

5. 期待の値のうち 1 つ以上を `X(正しい値, 外した値)` で書きます。`-Break` のときは外した値が使われるので、そのケースが落ちることを `-Break` で確かめます（落ちないチェックは、何も確かめていません）。
6. 回して通ることを確かめ、`docs\parity-e2e.tsv` の行を直します。E2E の列（6 列目）に `editing.test.mjs` と書き、通るケースなら状態を `e2e` にして、根拠の先頭にも `editing.test.mjs` を足します。印のあるケースなら、状態は `none` のままです。名前の違うケース（`flows.test.mjs` など）を指すときは、`flows.test.mjs › 主な流れ › 名前` と書きます。
7. `node tools\parity-e2e-check.mjs` で、表の問題が 0 であることを確かめます。

書き起こした例（印つき）:

```js
import assert from 'node:assert/strict';
import { describe, it, before, after, App, known } from '../lib.mjs';

describe('本文の編集のキー操作', () => {
  let app;
  before(async () => {
    app = await App.launch({ files: { '編集.md': '', 'リンク先.md': '# リンク先\n' } });
    await app.openMemo('編集');
  });
  after(() => app?.kill());

  async function withSelection(text, from, to, ...keys) {
    await app.setDoc(text);
    await app.select(from, to);
    for (const k of keys) await app.key(k);
    return app.doc();
  }

  it(
    'Ctrl+I: 太字の文字に押すと太字＋斜体になり、太字は外れない',
    known('jade-rs は外側の * を外して *太字* にする（editor/line_edit.rs の plan_wrap）', '外側を選んでいない', async () => {
      assert.equal(await withSelection('前 **太字** 後', 4, 6, 'Ctrl+I'), '前 ***太字*** 後', '外側を選んでいない');
    }),
  );
});
```

書き起こすときの注意:

- Electron 版の `describe` は、`before` で起動した 1 つのアプリをケースの間で使い回し、前のケースの続きから始まるケースがあります。写すときも同じ順・同じ使い回しにします。1 件だけ写すときは、前のケースが作った状態を `before` で作ってから始めます（`cases\lock.test.mjs`）。
- Electron 版のループの中の `it(\`${name}: …\`)` は、表では 1 件です。jade-rs でも同じテンプレートの文字のまま、ループの中に書きます（`cases\tabname.test.mjs`）。
- Electron 版の E2E は画面の動きを止めて回すので、jade-rs も既定で止めます。動きそのものを確かめるケースだけ、`App.launch({ motion: true })` にします。
- 待つときは `app.waitFor` か `waitUntil` を使い、決まった時間は寝ません。ほかのアプリの変更を拾うのを待つときは、上限を `EXTERNAL_TIMEOUT`（15 秒）にします。
- 「画面側でエラーが出ていない」のケース（表では `n/a`）は書き起こしません。
- キーは、Shift と数字・記号（`Ctrl+Shift+8`・`Ctrl+Shift+[`）も、Electron 版の書き方のまま `app.key` に渡します。命令の側が、今のキー配列で OS から届く形（日本語の配列の `Ctrl+Shift+7` は `ctrl-'`）にして流します。 1 つのキーごとに、押した出来事を描いてから、離した出来事も送ります（実物と同じ。GPUI は、フォーカスのあるボタンの Enter・Space のクリックを、離した出来事で起こします）。区域で離した出来事を送る命令は作りません。
- `painted` の `quads`・`glyphs` などの並びは描く組（同じ層・同じ字の画）ごとで、左から順ではありません。並びで見るときは、`bounds` で並べ替えます。
- 名前の無い所（本文の中の字・リンクなど）は、枠で読みます: `app.painted({ x, y, w, h })`・`app.pixels({ x, y, w, h })`。本文の位置（UTF-16）の点は `app.point(pos)`（`{ x, y: 上の端, h }`）と `app.charCenter(pos)`（字の真ん中）で求め、`app.clickAt(x, y)` で押します。
- `app.click` と `app.mouse` は、送った後に画面の全部を描き直させてから戻ります。実物のマウスは描き直しを強いないので、「描き直しを頼み忘れた」不具合（編集欄の外を押しても入力候補の窓が残る R137）は、これでは隠れます。確かめるときは `app.mouse(kind, x, y, { refresh: false })` で、汚れた所だけが描かれるのを待ちます（`cases/caret-shown.test.mjs`）。
- マウスを乗せるだけのときは `app.hover(x, y)` です。`app.mouse('move', …)` は、`app.mouse('down', …)` から `app.mouse('up', …)` までの間だけ押したままの動き（ドラッグ）になり、それ以外は乗せるだけです（OS と同じ）。
- マウスの出来事（乗せる・押す・離す・ホイール）を流すと、窓にマウスが乗ったことになります（OS の WM_MOUSEMOVE と同じ。`Window::e2e_set_hovered`）。OS のマウスポインターの形は変えません（ケースは `pointer` の状態で、描いた物の形を見ます）。
- 設定を変えるのは `app.setPrefs({ 名前: 値 })`、本文の倍率は `app.zoom(1 | -1 | 0)`、窓の大きさは `app.resize(w, h)` です（どれも core の命令。区域ごとに作らない）。
- タブ（`#tab-l-0`）を名前で押すと、タブの真ん中を押します。名前の短いタブでは、真ん中が閉じるボタンに重なり、タブが閉じることがあります。タブを選ぶときは、名前の字の所を `app.clickAt` で押します（misc の係が見つけた）。

## jade-rs だけのケース

Electron 版の E2E に無いケース（jade-rs で足した機能、書き起こしの途中で見つけた jade-rs だけの不具合）は、表（`docs\parity-e2e.tsv`）に行を足しません。印は次の 2 つで、表の検査（`tools\parity-e2e-check.mjs`）は、どちらも「表のどの行にも無いケース」にしません。

- `cases\flows.test.mjs` のケース（jade-rs の主な流れ。ファイルごと）
- どのファイルでも、名前が `（jade-rs）` で始まるケース（`it('（jade-rs）…', …)`。describe の名前でなく、ケースの名前の先頭）

それ以外のケースは、表のどれかの行が指すか、同じファイル・同じ名前の行が要ります（名前の書き間違いを止めるため）。

## 設定を変えたときの画面の崩れ（prefs-layout）

`cases\prefs-layout.test.mjs` は、画面の形・寸法・表示に効く設定を 1 つずつ既定の逆・下限・上限・全部の値にして、代表の画面（ホーム・メモ・分割・Ctrl+F の帯・Ctrl+P・検索の結果・設定画面・ヘルプ）で、崩れの印を取ります。印は `layout.mjs` が、要素の枠（`app.elements`）と描いた字（`app.painted`）から出します（縦に並ぶ・はみ出し・重なり・窓の外・字が切れる）。

- 設定を変えた画面は、既定の設定の同じ画面・同じ幅に無い印が出たら落ちます。既定の設定の画面は、わざとの作り（`layout.mjs` の `BY_DESIGN`）と既知の崩れ（テストの `KNOWN`。出る画面と設定に限る）のほかに印が出たら落ちます。
- ふだん（関門 ②）は窓の幅 760・12 通りで、30 秒ほどです。`$env:JADE_LAYOUT_FULL='1'` で、幅 1400 と 760・26 通りを回します（2 並びで 130 秒ほど）。このときは、`BY_DESIGN` の行のうち、どの画面の既定の設定にも出ない行（形を変えて理由の無くなった行）も落とします。
- 落ちたら、`%TEMP%\jade-prefs-layout\` に、組ごとの画像と一覧（`report-<幅>.txt`）、既定の設定の印（`base-<幅>.txt`）を残します。
- 判定は道具のテスト（`tools\layout-check.test.mjs`）で確かめます。

## 落ちると分かっている印

表の状態が `none`（jade-rs の動きが Electron 版と違う）のケースも、Electron 版の期待のまま書き、本体を `known` で包みます。

```js
it('名前', known('理由', '落ちる所', async () => { ... }));
```

- 理由: jade-rs の動きがどう違うかを書きます（表のメモ、`docs\regressions.md` の番号があればそれも）。
- 落ちる所: 落ちたときのメッセージに含まれるはずの文字です（`assert` のメッセージか、`waitFor` の `message`）。違う所で落ちたら NG にします。準備の途中で落ちたのを「分かっている落ち方」と取り違えないためです。
- 分かっている所で落ちれば `既知` と出し、全体は通ります。通ってしまったら NG にします（直ったのに印が残るのを止めるためです）。直したら印を外し、表の状態を `e2e` にします。
- `-Break` のときは回しません。
- `known` の印は、突き合わせのツールも読みます。印のあるケースを E2E の列に書いた行は `none`、印の無いケースを書いた行は `e2e` でないと、表の問題になります。

## 状態の出口・命令を足す

ケースが見たいものが状態に無いときは、アプリの側に足します。足すのは試験のための口と状態の出口だけで、不具合の直しはしません。

- 足す所は、Electron 版のファイルごとの `apps\jade-gpui\src\app\e2e\areas\<名前>.rs` です（34 ファイルとも、空の雛形があります）。そのファイルは、そのファイルのケースを書き起こすセッションだけが触ります。`areas\mod.rs` は触りません。
- 状態: `state` で `Some(json!({ ... }))` を返すと、状態の `s.<領域の名前>` に出ます（例: `areas\palette.rs`）。`app/` の中の private な項目も読めます（`areas` は `app` の子のモジュールです）。
- 命令: `command` で名前を見て `Some(Ok(値))` を返すと、ケースから `await app.area('editing', '名前', { 引数 })` で呼べます。命令の後は、描き直しを 1 回待ってから返します。知らない名前には `None` を返します。
- 領域の段の名前は、core の項目（`search`・`doc` など）と同じにできません。同じ名前の段を出すと、状態を読むときに分かる文で落ちます（`search` の領域は段を出さず、`sidebar` の段に出しています）。
- ウィンドウの大きさ・クリップボード・選ぶ画面の答えのように、2 つ以上の領域が使う命令は、core（`resize`・`set_clipboard`・`pick`）にあります。足す前に core と `lib.mjs` を探します。
- ほとんどのファイルのケースが見るものだけを、`areas\core.rs`（状態の上の段）に足します。`core.rs` と `lib.mjs` は、ほかのセッションと同時に触ると食い違うので、足すときはそのことを報告に書きます。
- 編集欄（`editor`）の中を読むときは、`apps\jade-gpui\src\editor\e2e.rs` に `e2e_` で始まる pub の関数を足します。
- 押す所に名前を付けるときは、まず `.id(...)` が付いているかを `app.elements()` で探し、無ければ `e2e::target(|| 名前)` を足します。

## ユーザーの PC に触る操作

ケースの中で、次の操作はユーザーの PC に出ます。「済み」でないものは、書き起こすときに、E2E のときだけ別の所へ向ける口を足します（Electron 版の `KM_TEST_OPEN_LOG` にあたるもの）。

| 操作 | 今 | 足すもの |
|---|---|---|
| クリップボード | E2E のクリップボード（プロセスの中だけ）を使う | 済み（`vendor\gpui\src\e2e.rs`・`win_clip.rs`） |
| メモ・フォルダの削除（OS のごみ箱） | E2E のごみ箱（`%APPDATA%\jade-gpui\e2e-trash`）へ移す（`app.trashed()`）。ごみ箱へ移すのは `delete::to_trash` だけ（単体テストが止める） | 済み（`e2e_outside.rs`） |
| ファイル・フォルダを選ぶ画面、保存先を選ぶ画面 | OS の画面を出さず、`app.pick` で並べた答えを使う。答えが無ければ、開くはやめた・保存は `app.exportDir`（`%APPDATA%\jade-gpui\e2e-export`）へ。保存先を選んでいる間を延ばすのは `env: { JADE_E2E_SLOW_PICK: 'ミリ秒' }` | 済み（`e2e_outside.rs`） |
| 既定のアプリ・ブラウザ・エクスプローラーで開く | 開かずに `%APPDATA%\jade-gpui\e2e-outside.log` に書く（`app.outside()`）。開く所は `e2e_outside::opened` を通す（単体テストが止める） | 済み（`e2e_outside.rs`） |
| 2 つ目の起動の合図・書き留め窓で、ウィンドウを出す | 出さずに記録する（`app.outside()` の `kind: 'show'`） | 済み（`resident.rs`） |
| 印刷の画面 | 出さずに記録する（`app.outside()` の `kind: 'print'`。的は文書の題）。文書は WebView2 で本当に組み立てる。印刷の画面を出す所は `e2e_outside::opened` を通す（単体テストが止める） | 済み（`webview/engine.rs`） |

## 無作為の操作のテスト

Electron 版の `test/renderer/randomops.js`（編集欄）と `test/soak/run.js`（アプリ全体）の書き起こしです。種から決まる並びで操作し、どんな操作でも成り立つ約束（不変条件）が破れないかを見ます。何を見るかと、Electron 版との突き合わせは `docs\parity-random.md` にあります。

| 回し方 | すること |
|---|---|
| `cases\random-editor.test.mjs`・`cases\random-app.test.mjs` | ふだんの E2E（関門 ②）で、短く回す。種は時刻から決め、落ちたら種を出す |
| `node tools\e2e\random\run.mjs editor --runs 500 [--seed N]` | 編集欄を長く回す。破れたら並びを縮めて出す |
| `node tools\e2e\random\run.mjs app --minutes 20 [--seed N]` | アプリ全体を決めた時間だけ回す。破れたら種と直前の 25 操作を出し、一時フォルダを残す |
| `powershell -NoProfile -File tools\e2e\soak.ps1` | 上の 2 つを続けて回し、最後に、ui-state.json を読むケースのファイルを、ディスクを 100ms 遅く見せかけて回す（設定のファイルを書く前に読む競り合いを捕まえる。昼休み・帰る前に回す使い方。`-OnlySlowDisk` でその段だけ） |

- ケースの方は、環境変数 `JADE_RANDOM_SEED`・`JADE_RANDOM_RUNS`（編集欄）・`JADE_RANDOM_STEPS`（アプリ全体）で、種と回数を変えられます。落ちたときに出た種を渡すと、同じ並びをやり直せます。
- 単体テストの性質のテスト（`jade_core::seeded::for_each_seed` を使うもの）も、同じ `JADE_RANDOM_SEED`・`JADE_RANDOM_RUNS` で種と回数を変えられます。
- 使う命令: `core.load_doc`（本文を、ファイルを読み直したのと同じ道で入れ替え、元に戻すの履歴を空にする。`app.loadDoc`）と、状態の `has_focus`（ウィンドウの中のどこかにフォーカスがあるか）。
- 不具合を見つけたら、直さずに、種と並びを親（計画の係）へ知らせます。並びを例のテストに写すときは `known` の印を付けます。

## 注意

- 実 Vault と `%APPDATA%\Jade` には触りません。
- 落ちると分かっているケースは、待ちの上限まで待ってから落ちます（ほかのアプリの変更を待つものは 15 秒）。数が増えると全体の時間に効くので、待ちの上限は Electron 版と同じにし、むやみに長くしません。
