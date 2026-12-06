# jade-gpui と Electron 版 Jade の見た目の違い

jade-gpui の見た目を Electron 版 Jade に合わせるための一覧です。
部品ごとに、何がどう違うか、出典の CSS、直すときに触る jade-gpui のファイルを書きます。
後半に、先に直す共通の土台と、部品ごとに並べて直す単位、その順番、並べたときにぶつかるファイルを書きます。

- Electron 版の CSS は `C:\projects\Jade\renderer\` の `style.css`・`shapes.css`・`themes.css` です。行番号は 2026-11-27 の Jade（`2bac744`）で確かめました。
- jade-gpui のパスは `apps/jade-gpui/src/` からの相対パスです。行番号は main の `dfa8f33` で確かめました。
- 比べた状態は、Light と Dark、窓枠とブロックの 4 組です。窓の大きさは 1280×800（125% の画面で 1600×1000）です。

## 基準の画像の撮り方

道具は `tools/visual/` にあります。

| ファイル | 役目 |
|---|---|
| `run.ps1` | 全体を回す。組ごとに jade-gpui を起動して画面の鍵を取り、鍵を持ったまま Electron 版を撮り、jade-gpui を撮り、鍵を返す |
| `scenes.json` | 撮る手順。両方のアプリが同じ手順を読む。片方だけの手は `app` で区別する |
| `electron-shoot.js` | Electron 版を、`KM_TEST_USER_DATA` の一時フォルダと隠したウィンドウで起動し、CDP でキーを送り、`capturePage` で撮る |
| `compose.ps1` | 2 つのフォルダの同じ名前の画像を左右に並べ、違う画素を赤で塗った画像と、違う画素の割合の表を作る |
| `same.ps1` | 2 回分の出力をアプリごとに比べ、撮り直しで同じ状態が撮れたかを表にする |
| `vault/` | 見本の Vault。見出し・リスト・チェックリスト・コード・表・引用・コールアウト・リンク・タグ・数式・図・ステータスを含む |

前提条件:

- `cargo build --release -p jade-gpui` で release 版を作ってあること。
- Electron 版の作業ツリー（既定は `C:\projects\Jade`）に `renderer\vendor` があること。無ければ、そこで `npm run build:vendor` を実行します。
- `node` が使えること。

実行するコマンド（リポジトリのルートで実行します）:

```powershell
powershell -NoProfile -File tools\visual\run.ps1
```

期待される結果: `.audit\visual\<時刻>\<テーマ>-<形>\` に次のものができます。1 組に約 1 分かかります。画面の鍵をほかの会話が持っているときは、空くまで待ちます（30 分まで）。

- `electron\<場面>.png` と `gpui\<場面>.png`。それぞれのアプリの画像です。
- `side\<場面>.png`。左が Electron 版、右が jade-gpui です。
- `diff\<場面>.png`。違う画素が赤です。文字の描き方が違うので、一致は求めません。違う所を探す手がかりに使います。
- `summary.tsv`。場面ごとの違う画素の割合です。

撮り直しで同じ状態が撮れたかを確かめるには、2 回分を比べます。

```powershell
powershell -NoProfile -File tools\visual\same.ps1 -A .audit\visual\<1 回目> -B .audit\visual\<2 回目>
```

期待される結果: すべての行が `same_state = yes` になり、「全部同じ状態で撮れました」と出ます。違う画素が 0.5% までなら同じ状態とみなします。jade-gpui の下の帯の「読み込み N ms」が回ごとに変わり、約 0.2% 違うためです。ホーム画面の見出しは撮った日の日付なので、同じ日に撮った 2 回を比べます。

ロールバック: 道具はアプリの設定と Vault に触れません。Electron 版は一時フォルダを使い、jade-gpui は drive.ps1 の一時の APPDATA と Vault のコピーを使います。途中で止まったときは `drive stop` で jade-gpui を止めて鍵を返します。`.audit\visual\` は消してかまいません。

撮り方の決まり:

- jade-gpui は `.claude/skills/verify/scripts/drive.ps1` で動かします。起動の前に `-UiState` でテーマ・形・窓の大きさを書いた `ui-state.json` を置きます。画像は `cshot`（PrintWindow でウィンドウ自身に描かせる）で撮るので、ほかの窓が重なっても写りません。
- jade-gpui は情報パネルを閉じ、呼び出しのキーを使わない設定で始めます。初回の状態を Electron 版にそろえるためと、ふだん使っている Jade とキーがぶつかって下の帯にエラーが出るのを避けるためです。
- jade-gpui の範囲は窓の中身だけです。OS のタイトルバーは画像に入りません。Electron 版は自前のタイトルバーが中身にあるので、画像に入ります。
- Electron 版の画面は 2 回撮っても画素まで同じでした。jade-gpui は OS のキー入力で動かすので、同じ PC でほかの作業がキーを送ると混ざります。作るときに 2 回、検索欄や本文によその文字（"brown"・"masen"）が入りました。`same.ps1` で 2 回分を比べると見つかるので、混ざった回は撮り直します。
- 情報パネルは、両方ともパレットに「情報パネル」と入れて開きます。jade-gpui で Ctrl+Shift+O が効かなかったためです（後の「見た目以外で見つけた違い」）。

直すときの決まり（Visual parity の手順 2）:

- Electron 版の画像が基準です。基準の画像を書き換えたり、撮り直して都合のよいものを選んだりしません。
- 差を小さくするために、撮る道具（`tools/visual/`・`scenes.json`・drive.ps1 の撮り方）を変えません。撮る手順に誤りがあると思ったら、直す前に相談します。
- 差を小さくするために、部品の作りを崩しません（画面に出す物を隠す、場面だけで効く分岐を入れる、など）。

## 違いが大きい上位 5 つ

1. タイトルバーと左端の細い列が無い。Electron 版は自前のタイトルバー（高さ 42px。ロゴ・パンくず兼コマンド欄・情報パネルのボタン・ウィンドウの操作）と、幅 44px の列（サイドバーの開閉・設定の歯車）を持ちます。jade-gpui は OS の枠を使い、どちらもありません。（済。タイトルバーは 1a5b69d、左端の列は b3ce81b）
2. アイコンが無く、文字で代わりをしている。Electron 版は `icons.js` の線画（24×24、線の太さ 1.8、既定 16px）です。jade-gpui は `▾ ● ⏸ ✓ ☐ ☑ ▍ ℹ 📌 🔒` などの文字で、`⏸ ☑ ℹ` は Windows で色付きの絵文字（青い四角・紫の箱）になります。
3. 本文の部品が、線の箱ではなく塗りと文字で描かれている。窓枠の Electron 版は「面を塗らず 1px の線で囲む」形です。jade-gpui はコールアウトを色で塗って左に 4px の線と絵文字を付け、引用は `▍`、箇条書きは `•`、チェックリストは `☐ ☑` の文字です。本文のタグとインラインコードに札の形がありません。
4. Ctrl+P とコマンドパレットの出方が違う。Electron 版はタイトルバーのパンくずがその場で入力欄になり、14px 下に結果の箱が出ます。jade-gpui は画面の上から 60px に幅 560px の白い箱を重ね、結果が 1 件でも高さが縮みません。角丸 6px と影はテーマと形に従いません。（済。529ff0c）
5. メモの題まわりとホーム画面の作りが違う。jade-gpui は題の下にファイルのパスの行と区切り線があり、題が本文と一緒にスクロールしません。「+ ステータス」「+ タグ」は点線の札ではなく緑の塗りです。ホームは今日の日付ではなく「Jade」の見出しで、幅いっぱいに広がり、抜粋に Markdown の記号が残ります。

## 部品ごとの違い

「土台」の列は、後の「共通の土台」のどれに依るかを示します（色・字・余・角・影・箱・絵・枠）。

| 部品 | 何がどう違うか | 出典の CSS | 触る jade-gpui のファイル | 土台 |
|---|---|---|---|---|
| タイトルバー | jade-gpui は OS の枠。Electron 版は高さ 36px（窓枠は 42px・下線なし）、地 `--bar-bg`、左にロゴと「Jade」（`--fs-sm`・字間 .08em・600）、中央に高さ 26px のパンくず兼コマンド欄（窓枠は塗らずに `--fr-rest` の線）、右に情報パネルのボタンと幅 46px の窓の操作（閉じるの hover は #e81123） | style.css 219〜268、shapes.css 128〜147 | `main.rs` 123〜128（枠なしの窓にする）、新しい `app/titlebar.rs`、`app/mod.rs` の render | 枠・絵 |
| 左端の細い列 | 済（b3ce81b。`app/rail.rs`）。ボタンの説明（title の吹き出し）も済（fix-behaviors。`src/tooltip.rs`） | style.css 68〜75、shapes.css 66、themes.css 69 | `app/mod.rs` の render、`app/rail.rs` | 色・絵 |
| タブ | 済（4ec9ce2・3b7d099。残りは「組 C で直したもの」）。帯の高さが 28px ではなく 32px で、編集欄の枠の線に乗らず別の帯になる。閉じる・未保存・ピン・鍵が文字（`× ● 📌 🔒 ⚠`）。最大幅が 280px ではなく 220px。帯の右の「＋」・鍵・分割を閉じるのボタンが無い。Ctrl+P で開いたタブが斜体のプレビューになる（Electron 版はプレビューのタブが無い） | style.css 320〜380、shapes.css 186〜202 | `app/panes.rs` `render_tabs` 134〜258・`tab_look` 655〜704 | 絵・箱 |
| サイドバーの上 | 済（c8d1337）。残り: 3 つ目のボタンは新規フォルダではなくフォルダを開く（jade-gpui にフォルダを作る操作が無い）、ボタンの説明の吹き出しが無い。直す前: 幅が 280px ではなく 300px。検索欄の枠が `--line` ではなく `input_border`、フォーカスの色が緑の `--accent` ではなく青の `caret`。プレースホルダーが長い。右の 3 つの線画ボタン（並び順・新規メモ・新規フォルダ）が無く、代わりに「メモ 6 件 ↕ 名前順 + フォルダ」の文字の行がある | style.css 27・58〜61・80、shapes.css 67 | `app/render.rs` 35〜99、`text_input.rs`、`theme.rs` 255〜260 | 色・絵 |
| ツリーの行 | 済（78b7d6b）。残り: 2 つ目以降のルートの上の区切りの線と余白（行の高さをそろえる uniform_list のため）、帳面のフォルダの太さ（--weight-folder 700）。直す前: 窓枠ではツリー全体を囲む 1px の箱（左上に「一覧」、右下に「1 / 6」）が無い。行の高さが 30px ではなく 26px、字下げが 16px ではなく 14px。フォルダとメモのアイコンが無く、矢印とステータスが文字。選択中の地に角丸と左右 6px の離れが無く、地が文字の幅で切れる | style.css 90〜170、shapes.css 69〜83・108〜111 | `app/render.rs` `tree_row_elements` 308〜483、`shape.rs` `side_selected` 99〜113 | 余・箱・絵・角 |
| ステータス欄 | 済（419f2b6・f52ecc1）。残り: 欄が Electron 版より約 6px 下にずれる（一覧とタグ欄の高さの分け方の差）、窓枠のフォーカス中の欄の線の強調色。直す前: 窓枠の箱が閉じていない（上の線だけで、左右と下の線が無い）。見出しに `▾` の文字が付く。印がすべて強調色の文字で、保留が `--warn` の黄にならない。`⏸` が青い絵文字になる。行が 26px ではなく 24px | shapes.css 42〜60・85〜98、style.css 139〜141・205 | `app/render.rs` 116〜208、`shape.rs` `pane_head` 157〜237、`app/mod.rs` `status_mark` 848〜855 | 箱・絵・色・余 |
| タグ欄 | 済（419f2b6）。高さは一覧と 2:1 で分け、中身より高くしない（行の数から計算）。残り: ステータス欄と同じ。直す前: 件数が見出しの右端ではなく「タグ（3）」と名前に付く。箱が閉じていない。行の高さと矢印がステータス欄と同じく違う。中身の高さが最大 240px 固定（Electron 版はツリーと 2:1 で分ける） | shapes.css 52・85〜87、style.css 187・205〜212 | `app/render.rs` 224〜292、`shape.rs` | 箱・絵・余 |
| 本文の見出し | 済（a8e5303）。残る違い: 開閉の印の回転のアニメーションは無い。直す前: 大きさが小さい（H1 25.1px 対 27.2px、H2 21.7 対 22.4）。太さが 600 ではなく 700。行の高さが 1.4 ではなく本文と同じ 1.8 で、見出しの間が広い。上の余白が em ではなく 8px 固定。開閉の印が hover の時だけ出る線画ではなく、常に出る `▾` の文字 | style.css 565〜572・676〜681、themes.css 28 | `style.rs` `line_container` 127〜176、`editor/render.rs` 1016〜1036 | 字・絵 |
| 段落と行間 | 済（d776fc5。紙の余白と題の左端）。残る違い: 字間 0.02em（GPUI に字間の指定が無い）、題の欄の高さと上の余白（組 A）。直す前: 字間 0.02em が無い。左の余白が約 46px ではなく 24px で、題と本文の左端が Electron 版より左に寄る。上の余白も少ない | style.css 446・517・667、shapes.css 153 | `style.rs` 129、`editor/render.rs` 305・364 | 余・字 |
| リスト | 済（fa329e8）。残る違い: 番号の幅をリストの一番長い番号でそろえない。直す前: 記号が描いた図形（段 0 は塗りの丸、段 1 は白抜きの丸、段 2 は四角。色は `--md-accent` の 85%）ではなく `•` の文字。番号の色が `--sub` ではなく本文の色 | style.css 656〜663 | `editor/preview.rs` 128〜140、`style.rs` 152 | 絵・色 |
| チェックリスト | 済（fa329e8）。残る違い: 枠の色が --sub（Electron 版はブラウザの既定の灰色）。直す前: 本物のチェックボックス（オンは `--md-accent` の塗りに白いチェック）ではなく `☐ ☑` の文字。`☑` が紫の絵文字になる | style.css 673 | `editor/preview.rs` 128〜134、`editor/render.rs` | 絵 |
| インラインコード | 済（9fadeb4。角丸の地と左右の余白）。残る違い: 等幅の字体と .88em（GPUI の文字の装飾は 1 行の中で字体・大きさを変えられない）、表のセルの中のコードは地が無い。直す前: 等幅の字体（`--font-mono`）と .88em の大きさ、左右 4px の余白、角丸が無く、文字の幅ぴったりに地を塗るだけ | style.css 595、themes.css 12 | `style.rs` 50〜53 | 字・角 |
| コードブロック | 済（362540f）。残る違い: コピーの後の「済」の印（画面下で知らせる）、コピーのボタンの分の右の余白（76px）は空けない。直す前: 窓枠の「塗らない 1px の線の箱、左上の線に言語名、右上にコピーの線画」ではなく、地を塗り、```` ``` ```` の行を薄い文字で出し、コピーは「コピー」の文字のボタン。行の高さが 1.6 ではなく 1.8、左右が 14px ではなく 24px。等幅が Consolas だけ | shapes.css 221〜254、style.css 731、themes.css 12 | `style.rs` 141〜149、`editor/render.rs` 1040〜1057、`theme.rs` 19 | 箱・絵・字 |
| 表 | 済（b51e6b5）。残る違い: 列の幅は文字数から決める（Electron 版はブラウザの表の自動の幅）、角のセルの角丸。直す前: 窓枠の「外枠だけ、見出しの下の線だけ、見出しは塗らない」ではなく、罫を全部引いた格子で、見出しの地を塗る。セルの余白が 4px 12px ではなく 8px。文字が .95em ではない | shapes.css 283〜285、style.css 782〜783 | `editor/render.rs` 631〜706 | 箱・余 |
| 引用 | 済（3b5ac5b）。直す前: 左の 3px の線（`--md-quote`、Light #3fb58c）ではなく、`▍` の文字が灰色の四角に見える | style.css 654 | `editor/preview.rs` 124、`style.rs` 150 | 絵・色 |
| コールアウト | 済（bb038af）。残る違い: 折りたためるコールアウトの開閉の印は、題の後ろではなく行の左外。直す前: 窓枠の「塗らない 1px の箱、上の線に種類の名前」ではなく、色の地と左の 4px の線と絵文字（`ℹ メモ` など）。色の値が `--co`（NOTE #4a8fe0 など）ではなく `theme.rs` の自前の値（NOTE #2f6fdd）。地が編集欄の右端まで伸びる | shapes.css 222〜229・260〜296、style.css 605〜611 | `editor/render.rs` 932〜937、`callout.rs` 31〜38、`theme.rs` 233〜253 | 箱・色・絵 |
| リンクとタグ | 済（9fadeb4・0a91b01）。残る違い: 無いリンクの下線が破線ではなく実線（GPUI に破線の下線が無い）、下線の離れ（3px）。直す前: `[[リンク]]` に下線が無い（Electron 版は 45% の色の下線、無いリンクは破線）。本文の `#タグ` が札（`--md-accent` の文字、accent 12% の地、角丸 `--radius-chip`）ではなく色だけ。太字が 600 ではなく 700 | style.css 316・574・596〜602 | `style.rs` 36・61〜67・97〜98、`theme.rs` 176〜178 | 色・角 |
| メモの題とプロパティ | 済（4895a43）。残り: 題が本文と一緒にスクロールしない。直す前: 題が本文と一緒にスクロールせず、下にファイルのパスの行と区切り線がある。「+ ステータス」「+ タグ」が点線の枠の札ではなく緑の塗り。タグの札に accent 30% の枠が無い。角丸が形に従わず 6px 固定。未保存の印が題の横に赤で出る（Electron 版は下の文字数の横） | style.css 312・454〜457・494〜510 | `app/render.rs` 649〜692、`app/mod.rs` `chip` 857〜865、`app/tag_field.rs` 141〜190 | 角・色 |
| ホーム画面 | 済（8f07191）。残り: 行に乗せたときのフォルダの表示（吹き出し）、左右の余白の 16〜40px の上下限（4% だけ）。直す前: 見出しが今日の日付と曜日ではなく「Jade」。最大幅 760px ではなく幅いっぱい。欄の見出しの後ろの線（窓枠）が無い。行にファイルのアイコンが無く、題の幅が 220px 固定、抜粋に Markdown の記号（`**太字**`）が残る。下の「新規メモ Ctrl+N」などのリンクが無い | style.css 398〜425、shapes.css 392〜393 | `app/render.rs` 752〜873 | 絵・余 |
| Ctrl+P | 済（529ff0c）。残り: 一致した語の印の角丸（GPUI の文字の地に角丸が無い）。帳面の形は見比べていない（撮る組に無い） | style.css 230〜268、shapes.css 131〜147 | `app/quick.rs` | 枠・箱・影・角・絵 |
| コマンドパレット | 済（529ff0c）。残り: コマンドの数と並び（Electron 版の 49 件に対して 40 件。見た目でなく機能の違いで、PARITY.md のコマンドパレットの行）。本文の大きさのコマンドは Electron 版に無いので、アイコンは近い絵（＋・−・検索） | style.css 258〜268 | `app/quick.rs`、`palette.rs` | Ctrl+P と同じ |
| 設定画面 | 大きさが min(960px, 94vw) × min(680px, 92vh) ではなく 820×560。窓枠の「縁から 8px 内の線の箱、題を線の上」が無い。ページの切り替えが上の 6 つの箱ではなく左の列。テーマが表（番号の札・見出しの行）ではない。形がセレクトではなく札のボタン。下の「閉じる」の帯が無い。チェックボックスが `☐ ☑` の文字 | style.css 990〜1105、shapes.css 313〜365 | `app/settings.rs` 250〜400 | 箱・影・絵 |
| 右の情報パネル | 済（3bfe8fa）。残り: アウトラインの今いる節の印（カーソルの移動で描き直されない）、畳んだ節を覚えない、窓枠の箱の左の余白 8px（Electron 版は 0）、リンクの節は jade-rs の追加。直す前: 幅が clamp(200px, 22vw, 260px) ではなく 280px。窓枠の節ごとの箱が無い。件数が見出しの右ではなく括弧。行に角丸が無く、今いる見出しの強調（accent 16% の地）が無い。タグの節が無く、リンクの節がある。jade-gpui は初回に開いている（Electron 版は閉じている） | style.css 277〜314、shapes.css 116〜124 | `app/render.rs` 879〜965、`ui_state.rs` 89 | 箱・余・色 |
| 分割表示 | 済（fdcea70。分割を閉じるボタンは 4ec9ce2）。外側の余白が `#panes` 0 4px＋`.content` 0 4px ではなく 8px。ペインごとの帯の右のボタンが無い。仕切りが 6px ではなく 5px。分割するのにタブが 2 つ要る（Electron 版はタブ 1 つでも右に開ける。見た目でなく操作の違い） | shapes.css 152〜153・173〜174・197 | `app/panes.rs` 384〜392・714〜776 | 余 |
| 下の帯 | ペインの文字数は済（2098bfb）。全体の下の帯は済（529ff0c。帯をやめ、お知らせは画面の下の中央のトースト）。知らせが消えるまでの時間も済（fix-behaviors。`app/notice.rs`。ふつう 6 秒・ボタン付き 10 秒・エラーは閉じるまで。Electron 版の notify と同じ） | style.css 459・474〜489・1151〜1166、shapes.css 208 | `app/panes.rs` 615〜652、`app/render.rs` の render_toasts | 余・字 |
| 余白と文字の大きさ | 文字の段（`--fs-xs` 12・`--fs-sm` 13・`--fs-ui` 14・`--fs-title` 28・`--fs-doc` 16）に名前の付いた値が無く、`text_xs` と `px(13.)` の直書きが画面の文字サイズの設定に付いてこない。余白は Tailwind の刻みと直書きが混ざる | themes.css 10〜19 | `style.rs`、`app/render.rs`・`app/panes.rs`・`app/settings.rs` の直書き | 字・余 |
| 色 | テーマの色は合っている（`themes_gen.rs` は themes.css から生成）。違いの元は 3 つ。自前の色（`callout_line`・`callout_bg`・`caret`・`input_border`）。生成していない変数（`--panel` の取り出し、`--input-bg`・`--btn-bg`・`--rail-bg`・`--side-input`・`--warn` の取り出し・`--line-soft`・`--shadow`・`--backdrop`・`--toast-*`）。`color-mix` の色（accent 7%・12%・14%・16%・30%）を `--selection` で代わりにしている | themes.css 全体、style.css の `color-mix` | `tools/gen-themes.mjs`、`themes_gen.rs`、`theme.rs` | 色 |
| 角丸 | `--radius-chip` が `ShapeDef` に無い。形に従わない固定の角丸が残る（`rounded_md` 6px が `app/quick.rs`・`app/mod.rs` `chip`・`app/tag_field.rs`、`rounded_sm` 2px が `editor/render.rs`・`app/tag_field.rs`） | shapes.css 28・401 | `tools/gen-themes.mjs`、`shapes_gen.rs`、`shape.rs` 57〜64 | 角 |
| 影 | テーマの `--shadow`（Light は 2 層）ではなく GPUI の `shadow_lg` 固定。帳面の「ぼかさない影」が使われていない | themes.css 74 | `theme.rs`、`shape.rs`、`app/quick.rs` 482、`app/settings.rs` 316 | 影 |
| アイコン | 部品が無い。assets に SVG が無い | icons.js 全体（PATHS 70 個） | 新しい `icons.rs`、`assets/`、`main.rs`（AssetSource の登録） | 絵 |

Dark とブロックで撮った画像でも、上の違いは同じように出ます。ブロックで目立つ違いは次のとおりです（`shapes.css` 401 行以降）。

- Electron 版のブロックは、欄の名前（一覧・ステータス・タグ・コールアウトの種類）と、タイトルバーの「JADE」を、右の端を斜めに切った塗りの札で出します。jade-gpui はステータス欄とタグ欄の見出しだけが斜めの札で、ツリーの「一覧」とコールアウトには札がありません。
- Electron 版のブロックは、文字数と行数を、斜めに切った札にアイコンを付けて下の右に出します。jade-gpui は文字だけです。
- Electron 版のブロックの本文の「+ ステータス」「+ タグ」は枠も地も無い文字です。jade-gpui は窓枠と同じ緑の塗りの札です。

## 見た目以外で見つけた違い

撮る手順を作るときに見つけたものです。見た目の直しとは別に扱います。

- （直した。fix-behaviors）Ctrl+P で開いたメモは普通のタブで開く。タブが 1 つでも右に空のペインを作って分割できる。
- jade-gpui は、本文にフォーカスがあるとき、SendKeys で送った Ctrl+Shift+O で情報パネルが開きませんでした（2026-11-28）。Ctrl+Shift+P は同じ送り方で開きます。キーの割り当てにぶつかる物は見つかりませんでした。実際のキーボードでは確かめていません。
- Electron 版には Ctrl+, の割り当てがありません（`renderer/palette.js` の「設定を開く」にキーが無い）。jade-gpui にはあります。
- jade-gpui は初回の起動で情報パネルが開いています（`ui_state.rs` 89 行の既定）。Electron 版は閉じています。

## 共通の土台

部品を直す前に入れるものです。部品の直しの多くがこれに依ります。生成物と全体で使う関数を触るので、1 本の変更で入れます。

| 略 | 土台 | 中身 | 置き場所 |
|---|---|---|---|
| 色 | 色の変数 | `--panel`・`--input-bg`・`--btn-bg`・`--rail-bg`・`--side-input`・`--warn`・`--line-soft`・`--shadow`・`--backdrop`・`--toast-*`・コールアウトの `--co` を生成して取り出す関数を足す。`color-mix` の色（accent 7%・12%・14%・16%・30%）を作る。自前の色（`callout_*`・`caret`・`input_border`）を消す | `tools/gen-themes.mjs` → `themes_gen.rs` → `theme.rs` |
| 字 | 文字の段 | `fs_xs`・`fs_sm`・`fs_ui`・`fs_title`・`fs_doc` を、画面の文字サイズの設定から計算する（`fs_xs` と `fs_sm` は下限 12px）。等幅の字体を Electron 版と同じ並びにする | `style.rs`（`TextPrefs` の隣）、`theme.rs` 19 |
| 余 | 余白と行の高さ | ツリーの行 30px・タグの行 26px・字下げ 16px・窓枠の箱の外の余白 14px 8px・札の高さ・文字数の帯の高さを、名前の付いた値にする | `shape.rs`、または新しい小さな定数の置き場 |
| 角 | 角丸 | `radius_chip` を `ShapeDef` に足し、`rounded_md`・`rounded_sm` の直書きを `shape::radius*` に置き換える | `tools/gen-themes.mjs` → `shapes_gen.rs` → `shape.rs` |
| 影 | 影 | テーマの `--shadow` を GPUI の `BoxShadow` の並びにする関数。帳面はぼかさない影に切り替える | `theme.rs`、`shape.rs` |
| 箱 | 名前の乗った箱 | 窓枠の「1px の線の箱、上の線に名前、右に件数、中身を閉じる左右と下の線」を 1 つの関数にする。ブロックでは面の箱になる | `shape.rs`（`pane_head` を箱に広げる） |
| 絵 | アイコン | `icons.js` の PATHS から SVG を作り、`icon(name, size)` で描く部品。色は文字色に従う | 新しい `icons.rs`、`assets/icons/`、`main.rs`。PATHS から生成すると Electron 版とずれない |
| 枠 | タイトルバー | 枠なしの窓、ドラッグの範囲、窓の操作のボタン、中央のパンくず兼コマンド欄 | `main.rs`、新しい `app/titlebar.rs`、`app/mod.rs` |

「枠」は大きいので、ほかの土台の後に別の 1 本にしてかまいません。Ctrl+P とコマンドパレットは「枠」の中央の欄を使うので、「枠」の後にします。

## 土台 1 で入れたもの（2026-11-28）

色・字・余・角・影・箱・絵の 7 つを入れました。値は `tools/gen-themes.mjs` が Electron 版の `themes.css`・`shapes.css`・`style.css`・`icons.js` から作ります（`themes_gen.rs`・`shapes_gen.rs`・`icons_gen.rs`・`assets/icons/`）。生成した Rust は rustfmt に通すので、`node tools/gen-themes.mjs --check` と `cargo fmt` が食い違いません。

部品で使う関数は次のとおりです。まだ使う所が無い関数には `#[expect(dead_code)]` が付いています。使い始めたら、その行を消します（消し忘れると clippy が知らせます）。

| 略 | 関数 | 使い方 |
|---|---|---|
| 色 | `theme::panel()`・`btn_bg()`・`rail_bg()`・`warn()`・`line_soft()`・`side_line_soft()`・`side_input()`・`backdrop()`・`toast_bg()`・`toast_text()` | 同じ名前の CSS 変数の色。`panel` は浮く物の地で、すりガラスの間も不透明 |
| 色 | `theme::tint(色, N)` | `color-mix(in srgb, 色 N%, transparent)`。タグの札の地は `tint(theme::accent(), 12.0)` |
| 色 | `theme::callout(kind)` | コールアウトの `--co`。地は `tint(callout(kind), 10.0)`。帳面は墨と朱 |
| 字 | `style::fs_xs()`・`fs_sm()`・`fs_ui()`・`fs_title()`・`fs_doc()` | 文字の段（px）。設定の文字サイズに付いてくる。`fs_xs`・`fs_sm` は下限 12px |
| 字 | `style::fs_calc(shape::STATUS_ROW_H)` など | 文字の段から決まる寸法（`FsCalc`）を px にする |
| 字 | `.font_mono()`・`.font_ui()`（`use crate::style::JadeStyled`） | 字体を Electron 版と同じ並びで付ける（等幅は Cascadia Mono → Consolas → BIZ UDGothic → MS Gothic） |
| 余 | `shape::TREE_ROW_H`・`TREE_INDENT`・`TAG_ROW_H`・`STATUS_ROW_H`・`CHIP_PAD_X/Y`・`CHIP_GAP`・`FRAME_BOX_MARGIN_X/Y`・`FRAME_BOX_RADIUS`・`FRAME_HEAD_H`・`BLOCK_HEAD_H`・`STATUS_BAR_H` など | CSS の規則から引いた寸法。名前の一覧は `shapes_gen.rs` の末尾 |
| 角 | `shape::radius_chip()` | 札の角丸（窓枠 4px、ブロック・帳面 0） |
| 影 | `.float_shadow()`（`JadeStyled`）、`theme::shadow()` | テーマの `--shadow` の層。帳面はぼかさない影 |
| 箱 | `shape::named_box(place, label, count, body)` | 名前の乗った箱。窓枠は線の箱、ブロックは斜めの札、帳面は文字。`body` が `None` なら畳んだ欄 |
| 絵 | `icons::icon(Icon::Folder, 16.0)` | 線のアイコン（icons.js の 70 個）。色は自分か親の `text_color` |
| 札 | `status_mark(s, place)`・`chip(ChipKind::Tag / Status(s) / Add, 文字)`（`app/mod.rs`） | ステータスの印と、タイトルの下の札 |

前後を `tools/visual/run.ps1` で撮って比べました（Light・Dark、窓枠・ブロックの 4 組、各 7 場面）。Electron 版との違う画素の割合は 28 場面のうち 27 で減りました（メモの画面は 5.61% → 5.41% など。ステータスの印がアイコンになり、「+ ステータス」「+ タグ」が点線の札になったため）。増えたのは Dark・ブロックの設定画面だけです（0.4089 → 0.4107）。札の高さが Electron 版と同じに増えて、設定画面の後ろのメモが数 px 下がったためで、壊れた所ではありません。

まだのもの: 帳面の札（点線の枠と `--chip` の地。GPUI に点線が無い）とステータスの角印、帳面の字体（BIZ UDPGothic）。`rounded_md`・`rounded_sm`・`shadow_lg`・`shadow_md` の直書きを置き換えるのは、それぞれの部品の組です。

## 組 C で直したもの（2026-11-28）

タブ・分割表示・ペインの文字数を `app/panes.rs` で直しました（ブランチ `claude/visual-c-tabs-9819e3`）。

| 部品 | コミット | 中身 | 部品の所の違う画素の割合（Light・Dark、窓枠 / ブロック） |
|---|---|---|---|
| タブ | 4ec9ce2・3b7d099 | 窓枠は 28px の帯の真ん中を枠の上の線に重ね、タブとボタンの後ろで線を切る。ブロック・帳面は 36px。閉じる・未保存・ピン・鍵を線のアイコンに。最大幅 280px。帯の右に「＋」・鍵・分割を閉じる | 窓枠 5.9% → 2.5%（両テーマ）、ブロック 6.3% → 0.4%（Light）・0.41% → 0.35%（Dark） |
| 分割表示 | fdcea70 | 枠の外側を 4px＋4px に。仕切りは 6px を左右に 3px ずつ重ね、線は真ん中の 2px | 窓枠 5.2% → 5.0%（Light）・4.8% → 4.6%（Dark）、ブロックは ±0.02% |
| ペインの文字数 | 2098bfb | 窓枠は枠の下の線の上に乗せて線を切る。ブロックは右下の札で左を斜めに切り、組ごとに色の四角いアイコン。帳面は罫の小さな箱 | 窓枠 7.6% → 6.8%（Light）・7.0% → 6.6%（Dark）、ブロック 33% → 11%（Light）・30% → 8.1%（Dark） |

測り方: 画像全体の割合は、サイドバーの幅の違い（組 A）で本文が横にずれるため、部品の直しにほとんど反応しません。そこで部品の帯の矩形だけを、jade-gpui の画像を上下左右にずらして最も合う位置で比べました（違うとみなす値は `compose.ps1` と同じ）。分割表示は、撮る仕組みの 07-split では jade-gpui が分割されない（下の「撮る仕組みで気づいたこと」）ので、jade-gpui を drive.ps1 で分割まで動かして撮り、Electron 版の 07-split と比べました。

残った違い:

- （直した。fix-behaviors）Ctrl+P で開いたタブは普通のタブになった。タブが 1 つでも、右に空のペインを作って分割できる。
- 帳面のタブの番号の箱（漢数字）（タブのマウスを乗せたときの説明は fix-behaviors で足した）、仕切りの線の強調（つかんでいる間）が無い。
- 帯の寸法（28px・36px・ペインの離れ 4px）は `shapes_gen.rs` に無いので `app/panes.rs` の定数に置いた。土台に移すなら `tools/gen-themes.mjs` に足す。ブロックの札の左の斜めの切り口（`cut_start`）も `shape::cut_end` の左右を返したものを `app/panes.rs` に置いた。
- 文字数の帯の上下の位置は、画面全体の下の帯（組 B）の分だけ Electron 版より上にある。

撮る仕組みで気づいたこと（直していません）:

- `run.ps1` は、画面の鍵を取る前に、全部の作業ツリーで共有する `%TEMP%jade-visual-ui-state.json` と `%TEMP%jade-visual-vault` を書きます。ほかの会話が同時に撮ると、鍵を待つ間に上書きされ、jade-gpui が違うテーマで撮られることがあります（Electron 版との違いが 99% になる）。その組だけ撮り直しました。
- `scenes.json` の `click [445, 20]`（仮開きのタブを押す手）は、Ctrl+P が普通のタブで開くようになったので外した（fix-behaviors）。

## 組 D で足したもの（2026-11-28）

本文の部品（見出し〜リンクとタグ）を直すときに足した、ほかの組も使える関数です。

| 関数 | 使い方 |
|---|---|
| `style::page_pad(幅)`・`Editor::page_pad()`・`style::LINE_PAD_L/R` | 本文の紙の余白（`.e-page` の clamp(16px, 4%, 40px)）と行の余白（6px・2px）。メモの題を本文の左端にそろえるのに使う。`app/mod.rs` の新規メモ・ヘルプの題はまだ 24px |
| `style::weight_title()` | 見出しとタイトルの太さ（`--weight-title`。`gen-themes.mjs` が `Theme::weight_title` を生成する） |
| `style::heading_em(段)` | 見出しの大きさと上下の余白（本文の何倍か） |
| `shape::standard()`・`shape::tag_paper()`・`theme::list_guide()` | 窓枠かブロックか、本文の札の地（`--tag-paper`）、リストの字下げ線（`--list-guide`） |
| `preview::conceal` の長さ 0 の範囲 | その位置に文字を足す（タグの札の余白の空白に使う） |

撮る道具の注意: `tools/visual/run.ps1` は `%TEMP%` の手順・設定・Vault を固定の名前で、画面の鍵を取る前に書きます。2 つの会話が同時に回すと、後の会話の手順で前の会話の jade-gpui が撮られました。組 D は `.audit/vd/` の写し（名前に `-vd` を付け、本文の中ほど 09-mid と末尾 08-end の場面を足したもの）で撮りました。

## 土台 2 の残りと組 B で入れたもの（2026-11-28）

- 左端の細い列（b3ce81b）: `app/rail.rs`。幅 44px・地 `--rail-bg`・上にサイドバーの開閉・下端に設定の歯車。窓枠・ブロックは右の線なし、帳面は綴じ代（縦の糸と 4 つの穴）を描く。共有モード中は隠す。
- Ctrl+P・コマンドパレット・全体の下の帯（529ff0c）: パンくずがその場で入力欄になり、下に結果の箱を出す。何を探すかは入力の先頭の 1 文字（`>`・`@`・`#`）。全体の下の帯をやめ、お知らせは画面の下の中央のトースト（`app/render.rs` の render_toasts）。
- 寸法は `tools/gen-titlebar.mjs` が作る `titlebar_gen.rs` の `RAIL_*`・`CMD_*`・`FRAME_CMD_*`・`BLOCK_CMD_*`・`TOAST_*`。

`tools/visual/run.ps1` で、main（605213b）・左端の列の後・組 B の後を撮って比べました（4 組 × 7 場面）。違う画素の割合は 28 場面のうち 23 で減りました。

| 場面 | Light・窓枠 | Dark・窓枠 | Light・ブロック | Dark・ブロック |
|---|---|---|---|---|
| Ctrl+P | 8.08% → 4.32% | 7.28% → 3.99% | 10.30% → 4.18% | 7.70% → 4.21% |
| コマンドパレット | 10.10% → 5.76% | 9.26% → 5.18% | 12.52% → 8.11% | 9.79% → 5.30% |
| メモの画面 | 5.41% → 5.05% | 5.28% → 4.86% | 8.57% → 7.26% | 5.81% → 5.03% |
| ホーム | 4.31% → 3.97% | 4.27% → 3.99% | 4.25% → 3.89% | 4.21% → 3.91% |

増えた 5 場面は、壊れた所ではありません。

- 分割表示（窓枠の 2 組。5.42% → 6.29% など）: 撮る手順の「タブを押して普通のタブにする」クリック（scenes.json の `[445, 20]`）が、タイトルバーが入ってからタイトルバーに当たり、分割できずに「タブが 2 つ以上あるときに分割できます」が出る。前は下の帯の文字だったのが、トーストになって本文の上に出たため。撮る手順は変えていない。
- 設定画面（Dark・窓枠、ブロックの 2 組）: 設定の窓の後ろのメモが、左端の列の分だけ右へ、下の帯の分だけ下へ広がったため。設定の窓は組 E。

撮るときの注意: run.ps1 は jade-gpui の設定を共有の `%TEMP%\jade-visual-ui-state.json` に書いてから画面の鍵を待つので、ほかの会話と並んで撮ると、別のテーマ・形で起動した組が混ざる（この回は 1 回目の 4 組がすべてそうだった）。組 B の会話は、本文の地と左上の札の画素を Electron 版と比べて、外れた組だけ撮り直した（作業ツリーの `.audit/check-sets.ps1`。git の外）。また、Ctrl+P は窓のフォーカスが外れると閉じる（Electron 版と同じ）ので、撮る間にほかの窓が前に出ると、その組は Ctrl+P が写らない。

## 組 A で直したもの（2026-11-28）

サイドバーまわり・ホーム・情報パネル・メモの題を直しました。先に `app/render.rs` を部品ごとのファイル（`sidebar.rs`・`side_panes.rs`・`home.rs`・`info_panel.rs`。題とお知らせは `render.rs` に残す）に分けました（cb5e69d。中身は変えていない）。

| 部品 | コミット | 中身 |
|---|---|---|
| サイドバーの上 | c8d1337 | 幅 280px、サイドバーの色の検索欄（`TextInput::set_side`）、並び順・新規メモ・フォルダを開くの線画ボタン |
| ツリーの行 | 78b7d6b | 線のアイコン・右寄せの件数・行 30px・字下げ 16px・幅いっぱいの選択中、一覧の箱（窓枠は「一覧」と「1 / 6」を線に乗せる、ブロックは札） |
| ステータス欄・タグ欄・お気に入り欄 | 419f2b6・f52ecc1 | `shape::named_box` の箱、.tag-row の行、タグ欄は一覧と 2:1 で中身より高くしない、ブロックのステータス欄は 4 行分を取る |
| ホーム画面 | 8f07191 | 今日の日付と曜日、最大幅 760px、書き出しは Markdown の記号を外す、下によく使う操作 |
| 右の情報パネル | 3bfe8fa | 幅 clamp(200px, 22vw, 260px)、節ごとの箱（畳める）、バックリンクの形、タグの節 |
| メモの題とプロパティ | 4895a43 | 上 28px・題の下 12px・札の下 14px、パスの行と区切り線と題の横の未保存の印をやめる、札の外すボタンを線のアイコンに |

足した関数: `shape::is_frame()`、`shape::named_box_chrome()`（箱の見出しと線の高さ。中身の高さに足すと箱の高さ）、`clock::LocalTime::home_title()`、`sidebar::tree_row_h()`。`named_box` は中身がスクロールできる縦の flex になり、中身の余白は置く側が付けます。使う所の無くなった `shape::pane_head` は消しました。

前後を撮って比べました（main 66c4fac の後と、組 A の後。4 組 × 7 場面）。違う画素の割合は 28 場面すべてで減りました。

| 場面 | Light・窓枠 | Dark・窓枠 | Light・ブロック | Dark・ブロック |
|---|---|---|---|---|
| ホーム | 3.95% → 3.27% | 3.97% → 3.15% | 3.86% → 2.00% | 3.88% → 1.97% |
| メモの画面 | 5.33% → 3.92% | 5.01% → 3.64% | 5.39% → 2.55% | 5.09% → 2.40% |
| 情報パネル | 7.20% → 5.73% | 6.37% → 5.31% | 7.98% → 4.57% | 7.08% → 4.16% |
| 分割表示 | 6.48% → 5.54% | 5.85% → 4.80% | 7.05% → 5.03% | 6.13% → 4.11% |

撮る道具の注意: この回も、ほかの会話の jade-gpui と並んで撮った。組 A は `tools/visual/` を作業ツリーの `.audit/va/` に写し、`%TEMP%` の名前に `-va` を付けて撮った（基準の画像と撮る手順は変えていない）。ほかの会話の Jade が Ctrl+Shift+N を持っていると、jade-gpui の下に「登録できません」のトーストが出て数が上がることがある。ホームの場面は、マウスの位置にある行に乗せた地が写ることがある（Electron 版は隠した窓なので写らない）。

## 直す順番と、並べる単位

```mermaid
flowchart LR
  F1[土台 1: 色・字・余・角・影・箱・絵] --> F2[土台 2: タイトルバーと左端の列]
  F1 --> A[組 A: サイドバー・ツリー・ステータス欄・タグ欄・情報パネル・ホーム・題]
  F1 --> C[組 C: タブ・分割表示・文字数]
  F1 --> D[組 D: 本文の部品]
  F1 --> E[組 E: 設定画面]
  F2 --> B[組 B: Ctrl+P・コマンドパレット・全体の下の帯]
```

1. 土台 1。色・字・余・角・影・箱・絵を 1 本で入れます。`tools/gen-themes.mjs` と生成物を触るので、分けると必ずぶつかります。`app/mod.rs` の `status_mark` と `chip` もここでアイコンと形に従う札に置き換えます（組 A と組 B の両方が使うため）。
2. 土台 2。タイトルバーと左端の列です。画面全体の並びが変わります。
3. 組 A〜E を並べて進めます。それぞれ触るファイルが重なりません。

| 組 | 部品 | 触るファイル | ぶつかる所 |
|---|---|---|---|
| A | サイドバーの上・ツリーの行・ステータス欄・タグ欄・情報パネル・ホーム画面・メモの題とプロパティ | `app/render.rs`、`app/tag_field.rs` | `app/render.rs` に 8 部品が集まります。1 人でまとめるか、先に部品ごとのファイルに分けてから並べます。全体の下の帯（組 B）も `app/render.rs` 969〜1048 にあるので、組 B と同時に触るときは、その範囲を組 B に任せます |
| B | Ctrl+P・コマンドパレット・全体の下の帯 | `app/quick.rs`、`palette.rs`、`app/mod.rs`、`app/titlebar.rs` | 土台 2 の後。`app/render.rs` の下の帯の範囲だけ組 A と重なります |
| C | タブ・分割表示・ペインの文字数 | `app/panes.rs` | 重なりません |
| D | 見出し・段落・リスト・チェックリスト・インラインコード・コードブロック・表・引用・コールアウト・リンクとタグ | `style.rs`、`editor/render.rs`、`editor/preview.rs`、`callout.rs` | 土台 1 の「字」が `style.rs` を触るので、土台 1 の後にします。`editor/preview.rs` の記号を図形に変えると、表示の位置の計算（`to_display`）も変わります |
| E | 設定画面 | `app/settings.rs` | 重なりません |

ぶつかりやすいファイルは、`app/render.rs`（8 部品）、`shape.rs`（箱・角丸・影を使うすべての部品）、`app/mod.rs`（タイトルバー・下の帯・札・ステータスの印）、`tools/gen-themes.mjs` とその生成物です。

## 画像

撮った画像は `.audit/visual/` に置き、git には入れません。代表の画像だけを `docs/visual/` に入れました（左 Electron 版、右 jade-gpui、Light・窓枠）。

- ホーム画面: [docs/visual/01-home.png](visual/01-home.png)
- メモを開いた画面（本文・サイドバー・タグ欄）: [docs/visual/03-memo.png](visual/03-memo.png)
- Ctrl+P: [docs/visual/02-quick-open.png](visual/02-quick-open.png)
- 設定画面: [docs/visual/05-settings.png](visual/05-settings.png)
- Dark・ブロックのメモの画面: [docs/visual/03-memo-dark-block.png](visual/03-memo-dark-block.png)

ほかの場面と組は、`run.ps1` を実行して `.audit/visual/<時刻>/<テーマ>-<形>/side/` を見ます。
