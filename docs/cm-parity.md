# 編集欄の操作の突き合わせ（CodeMirror 6 と jade-rs）

Electron 版の編集欄（CodeMirror 6）と jade-rs の編集欄に、同じ本文・同じ選択から同じ操作を流し、操作ごとに本文・選択・見えている位置を比べた結果です。2026-12-01 に作りました。道具は `tools\cm-parity\` です。

## 数え方（2026-12-01）

| 回し方 | 流した数 | 本文・選択の食い違い | 見える位置の食い違い | 落ちた・返事なし |
|---|---|---|---|---|
| 場面の表（本文 19 × 置く所 × 操作 116） | 10,882 通り | 1,362（132 組。同じ操作をまとめた数） | 166 | 0 |
| 無作為の並び 種 1（10 操作まで） | 200 本 | 44（うち表で出た操作 16） | 3 | 1 |
| 無作為の並び 種 2（10 操作まで） | 300 本 | 78（うち表で出た操作 21） | 4 | 3 |

- jade-rs は main の `2c2572d3` の release 版、Electron 版は `C:\projects\Jade` の作業ツリー（`renderer\vendor` はビルド済みの物）です。
- 無作為の並びは、CRLF と画像の本文を使わず、カーソルから 1 つで 4 つ以上の本文で食い違う操作（23 個）を並べません。表で出た操作でまた食い違った物は「既知」として数え、縮めません。
- 「落ちた・返事なし」の 4 件は、どれも Electron 版の側の例外です（後ろの「Electron 版の側で見つけた物」）。
- 表の結果の全部は `node tools\cm-parity\summarize.mjs target\cm-parity\table-all.jsonl` で出せます（道具を直した後に流し直した本文は、ファイルを後ろに並べると置き換わります）。

## 差の一覧（重い順）

重さの目安: **毎日** はふつうに書いていて毎日当たる、**データ** は本文が思わない形に変わる、**時々** は特定の場面だけ、**見た目** は動きは同じで見え方だけ。件数は場面の表の件数です。

### CodeMirror が合っていて、jade-rs が違う

| # | 重さ | 何が違うか | 最小の並び（本文の候補・置く所 → 操作） | CodeMirror | jade-rs | 件数 |
|---|---|---|---|---|---|---|
| 1 | 毎日 | **Ctrl+←→（Shift つきも）の止まる所。** 行の頭・尻で、CodeMirror は改行をまたいで次の語の境目まで進む。選択があると、CodeMirror は選択の端へ畳む。`---` のような記号の並びを 1 つの語として飛ぶ | para・10（空行の頭）→ Ctrl+← | 8（前の行の「。」の前） | 9（前の行の尻） | 125 |
| | | | para・選択 0〜9 → Ctrl+← | 0（選択の頭へ畳む） | 8（head から 1 語） | |
| 2 | 毎日 | **遠いカーソルへ流れきらない（R135 と同じ系統）。** Ctrl+End・遠い所に置いて打つ・Ctrl+Shift+End で、カーソルが画面の外に残る。打つたびに少しずつ近づく | many・0 → Ctrl+End | いちばん上 94 行目、カーソルが見える | いちばん上 24 行目、見えない | 166（見える位置） |
| 3 | 毎日 | **ホイール 1 目盛りの量。** jade-rs は OS の設定（3 行）を 1 行 20px として 60px 流す。Electron 版は Chromium の 100px | （feel.mjs） | 100px | 60px | － |
| 4 | 毎日・データ | **隠した記号の境目をクリックしたときの置き場所。** 太字の終わりをクリックすると、CodeMirror は `**` の外、jade-rs は内側に置く。続けて打つと、jade-rs では太字の中に入る。横線の行は、CodeMirror は行の尻、jade-rs は頭 | inline → 「太字」の終わりをクリックして x を打つ | `**太字**x` | `**太字x**` | 無作為 9 |
| 5 | 毎日 | **選択があるときの ↑↓。** CodeMirror は選択の端へ畳むだけで行を動かない（`cursorLineDown` の `rangeEnd`）。jade-rs は head から 1 行動く。見出しの行へ ↑ で入ると、CodeMirror は隠した `# ` の前、jade-rs は後ろに置く | hr・選択 0〜1 → ↓ | 1 | 2（次の行） | 35 |
| 6 | 時々 | **ドラッグで選ぶとき、端に置いても流れない。** CodeMirror は 50ms ごとに流す（端からの距離 × 0.7 + 8px）。**直した（2026-12-06、R207）**: 縦も同じ式・同じ時計で送り、送った後のマウスの下の字まで選択を伸ばす（`drag_select.rs` の drag_autoscroll。E2E `drag-autoscroll`）。押した所から 4px より動くまでは送らない（下の「わざと違える物」） | （feel.mjs）many の頭から下の端へ運んで 1 秒置く | 160px 流れる | 160px（直す前は 0px） | － |
| 7 | 時々・データ | **選んだ字をつかんで動かす（ドラッグ＆ドロップ）が無い。** CodeMirror は選択の中から運ぶと字を移す。jade-rs は新しく選び直す | nonl・選択 2〜8 → 選択の中から 0.63 へ運ぶ | 字が移る | 選び直す | 無作為 10 |
| 8 | 時々・データ | **CRLF の本文。** jade-rs は `\r\n` を 2 字として持ち、→・End で `\r` と `\n` の間に止まる。そこで Backspace・Delete を押すと `\r` だけ消え、見た目は何も変わらない。Alt+↑↓ で行の尻に `\r` が残る。CodeMirror は読み込みで LF にそろえる | crlf・4 → Backspace | `一行目二行目` | `一行目\r二行目`（見た目は変わらない） | 28 |
| 9 | 時々・データ | **Enter の後の字下げと空白。** 入れ子の箇条書きの行の頭で Enter を押すと、jade-rs は字下げを 2 倍にする。語の後ろの空白の前で Enter を押すと、CodeMirror は空白を消し、jade-rs は次の行の頭に残す | list・5（`  - 入れ子` の頭）→ Enter | `\n  - 入れ子` | `\n    - 入れ子` | 7 |
| 10 | 時々 | **Escape で選択を畳まない。** CodeMirror は選択を head へ畳む（`simplifySelection`）。Ctrl+K の後の `url` を選んだ状態から抜けるのにも使う | edges・選択 0〜1 → Escape | 1 | 0〜1 のまま | 18 |
| 11 | 時々・データ | **Ctrl+U で打った字が消える。** CodeMirror の Ctrl+U は選択だけを戻す（`undoSelection`）。jade-rs は本文を戻す | edges → 「 を打つ → Shift+Tab → Ctrl+U | `「a` | `a` | 無作為 2 |
| 12 | 時々 | **Ctrl+Enter で下に空行を入れない。** チェックの行でないとき、CodeMirror は `insertBlankLine`（行の尻で改行）。jade-rs は何もしない | edges・0 → Ctrl+Enter | `a\n` | `a` | 101 |
| 13 | 時々 | **ダブルクリックの範囲。** 空行・行の尻では、jade-rs は前の行の改行を選ぶ（CodeMirror は何も選ばない）。語の境目では、CodeMirror は押した所の右の字、jade-rs は左の語を選ぶ | para・10（空行）→ ダブルクリック | 10（選ばない） | 9〜10（改行） | 25 |
| 14 | 時々 | **PageUp・PageDown が、表・画像の行や短い本文で動かない。** CodeMirror は 1 画面送れないときは本文の頭・尻へ動く | image・12 → PageUp | 0 | 12（動かない） | 21 |
| 15 | 時々・データ | **画像の行の、隠した記法の中にカーソルがあると、見えない所に字が入る。** CodeMirror は画像を 1 字として扱い、後ろに入れる。矢印・クリックでは記法の中に入らないので、届く道は選択の命令（検索の当たり・元に戻すの選択など）だけ。届くかは確かめていない | image・12 → a を打つ | `…a.png)a` | `![絵](imagaes/a.png)` | 16 |

### 小さい差（直すかは親が決める）

| 重さ | 何が違うか | 例 | 件数 |
|---|---|---|---|
| 時々 | Ctrl+/（HTML のコメントにする）の後のカーソル。CodeMirror は同じ字の所、jade-rs は行の頭 | para・26 → 6 字右／行の頭 | 57 |
| 時々 | Ctrl+Shift+K（行を消す）の後のカーソル。最後の行で、jade-rs は離れた行の頭へ飛ぶ | para・43 → 42／11 | 33 |
| 時々 | 見出し・箇条書きの切り替え（Ctrl+Alt+1〜4・Ctrl+Alt+0・Ctrl+Shift+7〜9）。引用の行では、CodeMirror は `> ` を置き換え、jade-rs は前に足す（`# > 引用`）。切り替えた後のカーソルも違う | quote・0 → Ctrl+Alt+1 | 83 |
| 時々 | 後ろ向きの選択を括弧・記号で囲むと、jade-rs は選択の向きが前向きに変わる（続く Shift+矢印の伸びる側が変わる） | para・選択 35→12 → [ | 無作為 12 |
| 時々 | URL を選んだ字の上に貼ってリンクにした後、CodeMirror はリンクの字を選んだまま、jade-rs は後ろにカーソル | edges・選択 0〜1 → URL を貼る | 11 |
| 時々 | Ctrl+Delete で、字下げの前から消す範囲。CodeMirror は空白だけ、jade-rs は `  -` まで | list・5 → Ctrl+Delete | 2 |
| 時々 | 表のセル（タブ区切り）を行内コードの中に貼ると、CodeMirror はそのまま入れ、jade-rs は行の後ろに表を作る | code・47 → `A\tB\n1\t2` を貼る | 1 |
| 時々 | 表を整えるときの絵文字の幅。CodeMirror は 👍 を 2 桁、jade-rs は 1 桁と数え、空白が 1 つずれる | heading → 表を貼る → 👍 → Shift+Alt+↑ | 無作為 1 |
| 時々 | 表の行に付けた `- ` の後ろで Backspace。CodeMirror は `- ` を消し、jade-rs は空白だけ消す | table → Ctrl+Shift+8 → Backspace | 無作為 1 |
| 見た目 | リンクの行の Home。CodeMirror は隠した `[` の後ろ（1）、jade-rs は 0。画面ではどちらも行の頭 | link・32 → Home | 4 |
| 見た目 | Shift+↓ で囲いの行（` ```js `）へ入ると、CodeMirror は隠した囲いの行を飛ばし、jade-rs は囲いの行に止まる | code・4 → Shift+↓ | 4 |
| 見た目 | Ctrl+Alt+↑↓（カーソルを足す）の足す位置、Ctrl+Alt+[（折りたたみ）の後のカーソル | quote・11 → Ctrl+Alt+↑ | 25 |
| 割り当て無し | jade-rs に無い割り当て（直す前）: Alt+←→（構文の単位で動く。後で道具の測り違いと分かった。下の「道具で測れないキー」）・Shift+Alt+←→（構文の単位で選ぶ）・Ctrl+↑↓（Chromium の既定: 段落の頭・尻へ）・Ctrl+Shift+\（対の括弧へ）・Shift+Alt+A（ブロックのコメント） | edges・0 → Alt+→ | 767 |

### 割り当ての仕分け（波 1 で決めた。2026-12-01）

jade-rs に無かった割り当て（表で 767 件）を、足す物と、わざと足さない物に分けました。

| キー | Electron 版の動き | 決め | 理由 |
|---|---|---|---|
| Ctrl+↑↓（Shift つきも） | 前・次の行の頭へ（CodeMirror には割り当てが無く、Chromium の既定の動き） | 足した（R156） | 段落の頭へ跳ぶのは毎日使う。どの本文でも同じ決まりになることを、道具で確かめた |
| Shift+Alt+A | `<!-- -->` で範囲を囲む（toggleBlockComment） | 当て直した（R157） | jade-rs は Alt+A に当てていた。CodeMirror の `Alt-A` は大文字の A で Shift つき |
| Ctrl+Shift+ | 対の括弧へ（cursorMatchingBracket） | もとから同じ | jade-rs は `ctrl-|` に当てている（GPUI は Shift 後の字で渡す）。表の 3 件は、道具が `ctrl-shift-` で送った測り違い。道具を直した |
| Alt+←→ | Electron 版のアプリでは、編集欄より先に `renderer/navhist.js` 72〜83 行が受け取り、戻る・進むにする（CodeMirror の cursorSyntaxLeft/Right は動かない） | 足さない（もとから同じ） | jade-rs も戻る・進むに当てている。表の 168 件は、道具が編集欄だけを立てたので CodeMirror の割り当てが動いた測り違い。道具の語彙から外した（`SKIPPED_KEYS`） |
| Shift+Alt+←→ | 表の列を動かす（Jade の tableedit.js）。表の外では構文の単位で選ぶ（selectSyntaxLeft/Right） | 表の中だけ（もとから） | 表の外は Markdown の構文の木（lezer）の節の境目で選ぶので、jade-rs の行の解釈では同じ範囲を選べない。Jade のヘルプ・ショートカットの一覧に載っていない |

### 道具で測れないキー

道具は Electron 版の編集欄だけを立てるので、アプリ全体が編集欄より先に受け取るキーは、本物の Jade と違う動きになります。Electron 版の `renderer` で、`keydown` を編集欄より先に受け取る所（捕まえる段の `addEventListener(..., true)`）を洗いました（2026-12-01）。

| キー | 受け取る所 | 道具での扱い |
|---|---|---|
| Alt+←→ | `navhist.js` 72〜83 行（document・捕まえる段）。戻る・進む | 語彙から外した |
| 矢印・Enter・Esc など | `tablepicker.js` 69 行（window・捕まえる段）。表のマス目の選び方が開いている間だけ | 語彙に無い（開く操作を流さない） |
| 画像の拡大の窓のキー | `images.js` 140 行（document・捕まえる段）。窓が開いている間だけ | 同じ |

ほかに、アプリ全体のショートカット（`app.js` 41 行 `onShortcut`。Ctrl+F・Ctrl+Tab・Ctrl+\・Ctrl+1〜9 など）は、document の泡の段で編集欄の後に受け取ります。CodeMirror と同じキーは無いので、道具の測りには響きません（語彙にも入れていません）。

### 道具の側の測り違い（直した物と、残っている物）

| 何が起きたか | 直し方 | 直した後 |
|---|---|---|
| 画像の行では jade-rs の `point` が null で、カーソルが「見えない」と出た（50 件） | 行の枠（`#ln-番号`）が見えていれば、カーソルも見えているとする | 0 件 |
| 家族の絵文字（ZWJ の連なり）の途中に置いた。ユーザーの操作では届かない場所（27 件） | 置く所・押す所を書記素の境目に限る。道具のテストが、前の作りで落ちることを確かめた | 0 件 |
| CRLF の本文で、置く所を `\r` 込みの長さで決め、Electron 版の側が「選択が本文の外」で落ちた | 位置は `\r` を数えない位置で決め、jade-rs の側だけ jade-rs の位置に直す | 本物の差（一覧の 8）だけが残った |
| 打鍵の遅れの測りが、本文を入れ直すと外れた | 入れ直すたびに測りを足し直す | 測れた |
| 残っている: 長い行の折り返しの位置は、字の形が違うので合わない。折り返した行での End・↑↓ の 1〜2 字の差は、比べられない | － | － |
| 残っている: 道具は操作の間を空けずに流すので、CodeMirror の元に戻すは 500ms 以内の変更を 1 つにまとめる（`newGroupDelay`）。無作為で出た Ctrl+Z の食い違い 2 件は、このまとめ方の違いの可能性がある。人の速さで打ったときの比べは、まだしていない | － | － |

### Electron 版の側で見つけた物（参考）

無作為の並びで、CodeMirror の拡張が例外を出しました。jade-rs の差ではありませんが、Electron 版にもある不具合です。並びは `target\cm-parity\random-2.jsonl` の `error` の行にあります。

- `CodeMirror plugin crashed: Mark decorations may not be empty`（2 件。Ctrl+K の後に選んで書式など）
- `Position 29 is out of range for changeset of length 10`（1 件。hr の本文で見出し → PageUp → Ctrl+E → 選んで `(`）

## 波 1 の結果（カーソルと選択。2026-12-01）

枝 `claude/post3-cm6-fix1`（main `ae31c8ed` から）。直したのは R150〜R159（`docs\regressions.md`）。落ちるテストは E2E `toolse2ecasescm-parity-keys.test.mjs`（29 件。期待値は Electron 版から得た値）と、`editor\buffer.rs`・`editordefault_keys.rs` の単体テストです。

| 数 | 直す前（表 2026-12-01 朝） | 直した後 |
|---|---|---|
| 本文・選択の食い違い | 1,362 件・83 組 | 612 件・74 組 |
| 見える位置の食い違い | 166 件 | 14 件（多くは main に入った R135・R136 の直しで消えた） |

- 消えた組（本文・選択）: Shift+Alt+A・Ctrl+Enter・Ctrl+/（`map_pos` の直しで、コメントにした後のカーソルも合った）・Ctrl+←→・Ctrl+Shift+←→・Escape・Ctrl+Shift+。
- 減った組: Ctrl+↑↓・Ctrl+Shift+↑↓（84 → 16 ずつ）・Ctrl+Shift+K（32 → 5）・ダブルクリック（25 → 1）・↓（20 → 3）・↑（8 → 7）・PageUp・PageDown（21 → 13）。
- 増えた組: 無し。新しく出た組: トリプルクリックの後の見える位置（many の下の端で 2 件。CodeMirror は選択の head＝次の行の頭が画面の下の外、jade-rs は見える）。波 1 ではトリプルクリックを触っていない。main に入ったスクロールの直しの後に出た物と見る（確かめていない）。
- 比べ方: `node toolscm-paritydiff.mjs <前.jsonl> <後.jsonl>`。増えた組・新しく出た組があれば終了コード 1。

### 残った物（波 1 の範囲の分）

| 物 | 件数 | 原因 | 回す先 |
|---|---|---|---|
| Ctrl+↑↓・↑↓・Ctrl+Shift+K の着く所 | 64・10・5 | 箇条書き・引用の記号、コードの囲いの行など、隠した記号の前に着くか後ろに着くか（CodeMirror は記号の後ろ） | 波 2 の (4) |
| ダブルクリック（CRLF） | 1 | 行の尻の `\r` を字として選ぶ | 波 2 の (8) |
| PageUp・PageDown（many） | 13 | 1 画面の高さの差（行の高さ 28px と 28.8px、見えている高さ）で、1〜2 行ずれる。直す前からある | 波 3 で、見える位置と一緒に見る |
| 画面の遠く外のカーソルからの PageUp・PageDown | 表の外（2026-12-03 に手で測った） | ホイールで約 500px より遠くへ流してから押すと、CodeMirror は描いた範囲の端（見える所から約 500px。流した向きと履歴で変わる）の行に着く（@codemirror/view 3845 行の posAtCoords が、描いていない行を飛ばす）。jade-rs は、どれだけ流してもカーソルから 1 画面先。CodeMirror も約 500px までは、画面の中から押したときと同じ所（DOCS[8]・高さ 800 で、500px 流しても PageDown は 240、PageUp は 1164）。CodeMirror の描き方の都合なので、合わせない | 合わせない |
| まだ測っていない行が上にあるときの PageUp | 表の外（E2E `page-unmeasured`） | Ctrl+End・遠い行に置いた直後は、1 回で 2 画面ほど動き、少し流して画面の外から押すと着く行が違った。送った量を、一番上の行が動いた量で数えるようにして直した（R208。2026-12-06） | 直した |
| 見える所の外の、折り返した段落への ↑↓ | 表の外（E2E `updown-offscreen`） | 隣の行を描いていないと論理行の同じ列へ動いたので、上の外の段落へ ↑ で入ると頭の段へ飛び、全角の段では横の位置もずれた。今の行の端を一時に真ん中へ送って描いてから、見た目の段で動くようにして直した（R209。2026-12-06） | 直した |
| Ctrl+U | 無作為 2 | 何も変えない Shift+Tab の後で、CodeMirror はそれを選択の 1 歩として残す。打った直後の Ctrl+U で本文を戻すのは両方同じ | 直さない（使う場面が無い） |

### 元に戻すのまとまり（人の速さで測った）

道具は操作の間を空けずに流すので、人の速さ（字の間 100ms、まとまりの間 700ms）で両側に打ち、Ctrl+Z を押すたびの本文を比べました。jade-rs は改行までの入力を、間が空いても 1 つにまとめます。R163 として載せ、直していません。

| 打ち方 | CodeMirror（Ctrl+Z を押すたび） | jade-rs |
|---|---|---|
| 「abc」700ms「 de」 | `abc` → 空 | 空 |
| 1 字ずつ 600ms 空けて「abc」 | `ab` → `a` → 空 | 空 |
| 「ab」Enter「cd」（間 100ms） | `ab` → 空 | `ab
` → `ab` → 空 |

### 道具を関門に入れる案

- 表の全部は 14 分かかり、Electron 版のリポジトリ（`C:projectsJade` と、その `node_modules`・`renderer\vendor`）が要ります。関門 ①・② には重いので、次の 2 段に分ける案です。
  1. **関門 ②（レビューに出す前）に、短い表**: 本文の候補を 4 つ（para・list・inline・many）に絞った表（2,642 通り・約 3〜4 分）を流し、`toolscm-parityknown.json`（組ごとの件数。今の 612 件から作る）と比べて、増えた組・新しく出た組で落とす。Electron 版のリポジトリが無い所では、飛ばしたと出して通す。
  2. **夜に回す道具**（`toolse2esoak.ps1` と同じ所）で、表の全部と無作為の並び（種を日ごとに変える）。新しく出た組は、縮めた並びと一緒に書き出す。
- 既知の件数（known.json）は、直した波を取り込むたびに作り直します。減った物は自動で書き換え、増えた物は人が理由を書くまで落とします。
- 決めてもらうこと: 関門 ② に入れるか（3〜4 分増える）、夜だけにするか。

## 手ざわり（状態では比べられない物）

| 物 | Electron 版（CodeMirror 6） | jade-rs | 測ったか |
|---|---|---|---|
| 打鍵から描くまで | 100 行 7.0ms・2000 行 7.2ms・9000 行 9.3ms（中央。keydown から CodeMirror が次のコマで測り終えるまで。次のコマを待つ 8.3ms までを含み、描く時間を含まない） | 100 行 3.2ms・2000 行 3.0ms・9000 行 3.5ms（中央。`timed` の処理 + 描いた 1 コマ） | 測った（`feel.mjs`。測り方が同じではないので、桁と、本文の長さでの伸び方を見る。jade-rs の方が速く、9000 行でも伸びない） |
| ホイール 1 目盛り | 100px（Chromium。なめらかに動く） | 60px（OS の 3 行 × 20px。1 回で動く） | 量は測った。なめらかさは読んだだけ（jade-rs の `list_state.scroll_by` は動きを付けない） |
| ドラッグで端に置いたときの自動スクロール | 50ms ごとに、端からの距離 × 0.7 + 8px（`@codemirror/view` の `dragScrollSpeed`）。1 秒で 160px | 縦も横（折り返さない設定）も同じ式。50ms の刻みは始めた時からの期限で数える（Windows の時計の粒で 62.5ms ごとになり、8 割に落ちたため）。1 秒で 160px、はみ出し 30px で 580px/秒（2026-12-06。R207。E2E drag-autoscroll・nowrap） | 測った（feel.mjs で両側 160px。jade-rs は状態の scroll_px で測る） |
| カーソルの点滅 | 1.2 秒で点滅（`cursorBlinkRate: 1200`、`steps(1)`）。打つと点いたまま始め直す | 点滅しない（`editor\render.rs` に点滅の時計が無い） | 読んだだけ |
| 選択の塗り | `drawSelection` の層に `--selection` の色。背景のある行の端は `seledges.js` | 同じ色。行の端は `sel_edge`（`style.css` 534〜536 行の書き写し） | 読んだだけ。差は見つからない |
| IME の下線と候補の窓 | Chromium が組み立て中の字に下線を引き、候補の窓は OS がカーソルの枠から置く | 組み立て中の範囲（`marked`）に下線を引き、`bounds_for_range` が範囲の頭のカーソルの枠を返す（範囲の尻ではない） | 読んだだけ。候補の窓の位置は、変換中の字が長いときに Electron 版と違う可能性がある（確かめていない） |

## 直しの見積もり

| 大きさ | 物 |
|---|---|
| 小さい（キー 1 つ・関数 1 つ） | 5（選択があるときの ↑↓）・10（Escape）・11（Ctrl+U）・12（Ctrl+Enter）・13（ダブルクリック）・14（PageUp・PageDown）・1 のうち選択があるときの Ctrl+←→・小さい差の多く |
| 中くらい（決まりを書き起こす） | 1（語の境目の決まり。`@codemirror/commands` の `moveByGroup` と `charCategorizer` の書き起こし）・4（隠した記号の境目のクリック。`drag_select.rs` の補正とかみ合う）・9（Enter の字下げと空白）・3（ホイールの量。すべてのスクロールに効くので、撮り比べが要る）・15（画像の記法を 1 字として扱う） |
| 土台に響く | 2（遠いカーソルへ流す。R135 の直しが `claude/post3-search` 枝にある。その枝で測り直す）・6（ドラッグの自動スクロール。マウスが行の外にあっても選択を伸ばす仕組みと時計が要る）・7（ドラッグ＆ドロップ）・8（CRLF。読み込みで LF にそろえ、保存で戻すなら、ファイルの読み書きに触る） |

## 道具

```mermaid
flowchart LR
  R[run.mjs] --> C[compare.mjs<br>操作ごとに比べる]
  C --> CM[sides.mjs CmSide] --> D[cm.mjs] -->|127.0.0.1 のソケット| E[electron-main.cjs<br>offscreen の窓] --> H[host.mjs<br>Electron 版の mdeditor.js]
  C --> RS[sides.mjs RsSide] --> L[tools\e2e\lib.mjs] --> J[jade-gpui.exe<br>JADE_E2E=1]
```

- **Electron 版の側**は、Electron 版の `test\renderer` と同じ立て方です。`renderer\mdeditor.js` の `initCodeEditor` と `createDocState` で、アプリと同じ拡張・キーの割り当ての編集欄を作ります。入れ子もアプリと同じ `.e-scroll > .e-page > .e-body` で、タイトル欄と本文が一緒にスクロールします。貼り付けの受け口は、アプリ（`editor.js` 390 行）と同じく URL のリンク化と表を先に通します。Electron 版のリポジトリは読むだけで、`node_modules\electron` と `renderer\vendor` を使います。
- キーとマウスは DevTools のプロトコル（`Input.dispatchKeyEvent`・`Input.insertText`・`Input.dispatchMouseEvent`）で送ります。合成の `KeyboardEvent` と違い、割り当ての無いキーでのブラウザの既定の動き（Ctrl+↓ で段落の終わりへ、など）まで本物と同じになります。キーボードの配列は US として送ります。
- 窓は `show: false` の offscreen の描画です。隠した窓のままでは requestAnimationFrame が 1 秒に 1 回に絞られ、CodeMirror の測り直しとスクロールが遅れて、1 操作に 1〜2 秒かかりました。
- **jade-rs の側**は E2E の土台（`tools\e2e\lib.mjs`。窓を出さない release 版）です。打つ字は IME の確定と同じ道（`app.type`）、Electron 版の側は `Input.insertText` で、どちらも IME の確定にあたります。
- どちらの側も、ユーザーの画面・キーボード・マウス・クリップボードを使いません。設定の置き場所は一時フォルダです（`%APPDATA%\Jade` に触りません）。

### 比べるもの

| 比べるもの | 両側での読み方 | 食い違いとみなす所 |
|---|---|---|
| 本文 | CodeMirror の `doc.toString()`、jade-rs の `doc.text` | 1 字でも違う |
| 選択 | すべての範囲の `[anchor, head]`（UTF-16）。主の選択を先頭に | 主の選択が違う。ほかの範囲は順を問わない |
| カーソルが見えるか | 主の選択の head の字の枠が、スクロールの枠の中にあるか | 片方だけ見えている |
| いちばん上の行 | 画面のいちばん上に見えている本文の行（タイトル欄が見えていれば 0） | 見えている行の数の 1 割（2 行以上）を超えて違う |

- 本文・選択が食い違ったら、その並びはそこで止めます。その後は比べても意味が無いためです。
- 見えている位置は、行の高さ（CodeMirror 28px・jade-rs 28.8px）と字の幅が両側で少し違うので、ゆるく比べます。食い違っても止めず、最初の 1 つを残します。
- 本文の欄の幅は jade-rs に合わせます（`.e-page` の幅の上限を、jade-rs の行の幅 + 余白にする）。字の形が違うので、長い行の折り返しの位置は同じにはなりません。

### 語彙

- 操作: キー（`vocab.mjs` の `KEYS`。83 個）・打つ字（半角・全角・絵文字・結合文字・記法の記号・自動で閉じる括弧）・貼り付け（1 行・複数行・URL・表のセル・末尾の改行つき）・選ぶ・クリック（1・2・3 回、Shift つき）・ドラッグ。
- キーの漏れは機械で止めます。`run.mjs bindings` が、立てた編集欄の keymap の facet から割り当ての全部（80 個）を `cm-bindings.json` に書き、道具のテスト（`tools\cm-parity.test.mjs`）が、その全部が `KEYS` か `SKIPPED_KEYS`（比べない理由つき）にあることを確かめます。Ctrl+F などの検索はアプリの側（`palette.js`・`find.js`）の割り当てで、編集欄の keymap には無いので、ここでは比べません。
- 本文の候補（`DOCS`）: ふつうの段落・長い折り返しの行・日本語・見出し・箇条書き（入れ子・番号・チェック）・引用とコールアウト・コード（囲い・行内）・表・リンクと [[メモ]] と URL・行内の書式・画像・水平線・空行の連なり・1 字だけ・最後の改行なし・CRLF・絵文字と結合文字・空・長い本文（121 行）。

### 回し方

```powershell
node tools\cm-parity\run.mjs table
```

```powershell
node tools\cm-parity\run.mjs random --seed 1 --runs 200 --avoid target\cm-parity\table.jsonl
```

```powershell
node tools\cm-parity\run.mjs replay '{"doc":"list","start":[5,5],"ops":[{"op":"key","key":"Enter"}]}'
```

```powershell
node tools\cm-parity\summarize.mjs target\cm-parity\table.jsonl
```

- `table`: 場面の表（本文の候補 × 置く所 × 操作 1 つ）。置く所は本文ごとに決まった場所（先頭・末尾・2 行目の頭と尻・いちばん長い行の真ん中・最後の空でない行の尻）と、1 行目を選んだ所。`--doc`・`--key`・`--limit` で絞れます。
- `random`: 種つきの無作為の並び。同じ種からは同じ並びになります。本文・選択が食い違った並びは、同じ種類の食い違いが出続ける短い並びまで縮めます。`--avoid` に表の結果を渡すと、1 つだけで食い違う操作を並べません（並びの多くがそこで止まり、組み合わせでだけ出る食い違いに届かないため）。
- `replay`: 1 つの並びを、操作ごとに両側の状態を出しながらやり直します。
- 結果は `target\cm-parity\<名前>.jsonl`（食い違い 1 つにつき 1 行。並び・食い違った操作・その前と両側の状態）です。
- jade-rs は `target\release\jade-gpui.exe`（`JADE_E2E_EXE` で替えられる）、Electron 版は `C:\projects\Jade`（`JADE_ELECTRON_REPO`）です。Electron 版は `npm install` と `renderer\vendor` のビルドが済んでいる必要があります。
- 道具のテスト（`tools\cm-parity.test.mjs`）は Electron も jade-rs も起こさないので、関門 ① の「道具のテスト」に入ります。突き合わせそのものを関門に入れる（食い違いを既知として数え、新しい食い違いで落とす）かは、まだ決めていません。

### 関門と夜の道具（波 2 で入れた。2026-12-01）

- 関門 ②・④（`tools\gate.ps1 -Stage review`・`merge`）は、E2E の後に短い表を流します: `node tools\cm-parity\run.mjs table --quick --check tools\cm-parity\known-quick.json`。本文は para・list・inline・many の 4 つ（2,642 通り、約 3 分 15 秒）。組ごとの食い違いの件数が既知の件数を超えるか、新しい組が出たら落ちます。同じビルドで 2 回流して、2 回とも 41 組 197 件でした（揺れなし）。Electron 版（`npm install`・`renderer\vendor` のビルド済み）が無ければ、飛ばしたと出して OK とは出しません。`-SkipE2E` でも飛ばします。CLAUDE.md の関門の表は、まだ書き換えていません。
- 夜の道具は `node tools\cm-parity\nightly.mjs [--runs N]` です。表の全部を `known-full.json` と比べ、その日の日付から作る種で無作為の並びを N 本（既定 300）流します。結果は `target\cm-parity\nightly-<日付>\`（`summary.md`・`table.jsonl`・`random.jsonl`）。回す仕掛け（いつ・どこで）は、まだ決めていません。
- 既知の件数は、直した波を取り込むたびに作り直します: `node tools\cm-parity\run.mjs table --quick --write-known tools\cm-parity\known-quick.json`（全部は `table --write-known tools\cm-parity\known-full.json`）。増えた組を既知に入れるときは、理由をこの文書に書きます。

## 波 2 の途中（2026-12-01）

- R163・R164: 元に戻すのまとまり（newGroupDelay 500ms・打つと消すをまとめる・Enter と貼り付けと書式は新しいまとまり）と、元に戻して保存した時の本文になったら未保存の印を消す。E2E `tools\e2e\cases\cm-parity-undo.test.mjs`（人の速さの 7 つの並び）。道具の語彙に「待つ」（`{ op: 'wait', ms }`）と、未保存の印の比べ（食い違いの種類 `dirty`）を足した。
- R165: Enter・Shift+Enter のふつうの改行（insertNewlineAndIndent）。Enter・Shift+Enter の組は 7 件 → 1 件。
- **CRLF（一覧の 8）は、道具の測り違いでした。** jade-rs も、ファイルを読むときに LF にそろえ（`jade-core` の `textfile::decode`）、保存で元の改行に戻します（CRLF のファイルを開いて打ち、保存すると `\r\n` のまま。E2E の土台で確かめた）。貼り付けもそろえます。道具は E2E の `load_doc` に `\r\n` のまま渡していて、ファイルからは入らない本文を作っていました。道具を直し、CRLF に固有の 28 件は 0 件になりました。
- 隠した記号の境目のカーソル（一覧の 4）の根っこは、記号を見せる範囲の違いでした。Electron 版はカーソルが触れている部品（太字・リンクなど）の記号だけを見せ（`renderer/reveal.js` の `marksShown`）、jade-rs はカーソルの行の記号を全部見せます。同じ行にカーソルがあるとき、Electron 版では隠れた `**` の境目を押すと記号の後ろに着き、jade-rs では見えている `**` の前に着きます（行内の書式の本文で 12 か所。別の行にカーソルがあれば同じ）。親に案を出して、決めてもらう。
- 波 1 の後に新しく出た組（many の下の端でのトリプルクリックの後の見える位置、2 件）は、マウスの道の差ではありませんでした。両側とも、トリプルクリックでは画面を流しません（CodeMirror 75 → 75 行目、jade-rs 77 → 77 行目）。1 回のクリックも、いちばん下に見えている行で流れません。差はその前の、選択の命令でカーソル（100 行目）を見せた時点で出ていて、jade-rs はカーソルの下を 1〜2 行多く空けて流します（CodeMirror は nearest。↓ でも 76 と 78）。トリプルクリックで選択の頭が 101 行目の頭になると、CodeMirror では画面の下の外、jade-rs では見える、という差になります。カーソルを見せるときの余白の差として、波 3（見える位置）で扱います（2026-12-01。道具で確かめた）。

## 折り返さない設定（jade-rs だけ）で合わせない物（2026-12-03）

設定「折り返し」をオフにしたときの手本は、CodeMirror 6 から lineWrapping を外した動きです（道具の `?nowrap=1`）。そのうち、わざと合わせない物です。

| 物 | CodeMirror 6 | jade-rs | 理由 |
|---|---|---|---|
| コードブロックのコピーのボタン | 中身の右の端（一番長い行の尻の 2px 後ろ）の 8px 内側。中身と一緒に動き、長い行があると、左の端にいる間は見えない（`.cm-copy` は `.cm-line` の右 8px。折り返さない `.cm-line` は中身の幅） | 見える所の右の端の 8px 内側に留まる。コードの箱の地も見える所の右の端まで（E2E nowrap「コピーのボタンは見える所の右の端に留まり」） | 押せる物が、横に送らないと見えないのは使い心地で劣る。折り返さない表示は Electron 版に無いので、合わせる見た目の手本も無い（親の決め。ユーザーに伝えて、変えたいと言われたら変える） |

## ドラッグの自動スクロールで合わせない物（2026-12-06。R207）

| 物 | CodeMirror 6 | jade-rs | 理由 |
|---|---|---|---|
| 送り始め | 押した後のどの動いた知らせでも、端の近くなら送り始める（@codemirror/view の MouseSelection.move） | 押した所から 4px（縦横の大きい方）より動いてから送り始める（`drag_select.rs` の DragMotion。Windows のドラッグの始まりの既定 SM_CXDRAG と同じ） | Windows は、動かさなくても同じ位置の動いた知らせを送ることがある。端の近くを押しただけで送ると、「押しただけでは縦に送らない」決め（2026-12-04）が破れる（E2E drag-autoscroll の「押しただけ」は、この守りを外すと落ちることを確かめた） |
| マウスが見える所の外にあるときの選択の尻 | マウスの位置の字（見える所の外でも、描いてある範囲なら、その字まで選ぶ） | 見える所の端に描いた段の字（`offset_at_height` は描いた行だけを見る） | 送るたびに端の段が進むので、選べる範囲は同じ。選択の尻がいつも見えている |
