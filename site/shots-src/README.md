# ホームページの画面の絵（Rust 版から撮る）

ホームページ（`site/src`）に載せるアプリの画面は、すべて Rust 版 Jade（`target\release\jade-gpui.exe`）から撮ります。Electron 版の画面は載せません。ここにあるのは、絵ごとの起動の設定と手順、それを撮る台本です。

## 前提

- `target\release\jade-gpui.exe` ができている（この台本は、ビルドしません）。
- 画面の拡大率が 125% の PC で撮る。絵の大きさは「窓の大きさ × 1.25」になり、ページは、その値で絵の幅と高さを書く（`site/src/data/shots.ts` の `SCALE`）。ほかの拡大率で撮ったときは、`SCALE` を合わせる。
- 開くメモは、サンプルの Vault（`docs/screenshots/vault`）。実 Vault と `%APPDATA%\Jade` には触らない（`drive.ps1` が一時フォルダで起動する）。
- 画面への入力は、`.claude\skills\verify\scripts\drive.ps1` だけで行う。ユーザーが画面を使っている間は、`drive.ps1` が待つ。

## 撮り方

リポジトリのルートで、次を実行します。全部で 30 分ほどかかります（22 枚。1 枚 1〜2 分）。

```powershell
powershell -NoProfile -File site\shots-src\take.ps1
```

名前を選んで撮るときは、`-Names` に並べます。

```powershell
powershell -NoProfile -File site\shots-src\take.ps1 -Names hero,vars
```

期待される結果: 絵ごとに「`<名前>: <幅>×<高さ>（窓 <幅>×<高さ>、拡大率 1.25）← <撮った元の画像>`」が出て、`site\public\shots\<名前>.png` が置き換わる。最後に `exit: 0`。

撮り直したら、ページの切り抜きと印の位置が、絵の中の同じ所を指しているかを、絵を開いて確かめます（`site/src/pages/index.astro` の `LOOK_*`・`STEP*`・`*_MARKS`、`site/src/data/figure.tsx` の印の場所・`PHONE_RECT`・`SIDE_RECT`・`mshot` の `rect`）。位置は、撮った窓の CSS の px です。印が字に重ならないことは `node site/design/tools/markink.mjs site` が確かめます。

元に戻すときは、`git restore site/public/shots` で、コミットした絵に戻します。

## 絵と設定

明暗は「ダーク」（`appearance`。テーマ「Stone Dark」）、情報パネルは閉じる、ほかのアプリの上から呼ぶキーは使わない（`hotkey`・`captureHotkey` を空にする。撮っている間に、ユーザーの Jade とキーを取り合わない）。どの絵も、撮る前にマウスを窓の上の端（`move 200 22`）に置く（本文の上にあると、図の「クリックで編集」の札などが出る）。

| 名前 | 窓（CSS の px） | 開く物 | ページでの使い所 |
|---|---|---|---|
| `fig` | 1128×888 | DB のバックアップ手順 | 図 1（最初の 1 画面）。動く画面を出さない画面と、出すまでの間 |
| `fig-cursor` | 1128×888 | 同じ。見出し「手順」を押す | 一覧の 1 のボタンを押した後（動く画面を出さない画面）。図 2 の見た目 |
| `fig-panel` | 1128×888 | 同じ。右上の情報パネルのボタンを押す | 一覧の 2 のボタンの後と、2 の説明の小さい絵。図 3 の手順 1（コードブロック） |
| `fig-find` | 1128×888 | 同じ。Ctrl+P で「手順」と打つ | 一覧の 3 のボタンの後 |
| `fig-settings` | 1128×888 | 同じ。歯車を押す | 一覧の 4 のボタンの後 |
| `fig-diagram` | 1128×888 | 同じ。一覧の「デプロイの流れ」を押す | 一覧の 5 のボタンの後。図 4 の見た目 |
| `fig-tag` | 1128×888 | 同じ。タグの欄の「infra」を押す | 一覧の 6 のボタンの後 |
| `fig-vars` | 1128×888 | 同じ。コードブロックのコピーを押す | 一覧の 7 のボタンの後 |
| `vars-filled` | 1128×888 | `fig-vars` と同じ。変数に前の値がある | 図 3 の手順 2（変数を入れてコピーする窓） |
| `phone-fig` | 784×960 | DB のバックアップ手順 | 幅 800px 以下の図 1（本文の欄だけを切り抜く）。図 3 の手順 1 |
| `phone-find` | 784×960 | 同じ。Ctrl+P で「手順」と打つ | 幅 800px 以下の、一覧の 3 の説明の小さい絵 |
| `phone-cursor` | 784×960 | 同じ。見出し「手順」を押す | 幅 800px 以下の図 2 の見た目 |
| `phone-side` | 784×744 | 同じ | 幅 800px 以下の「図 1 の続き」（サイドバー） |
| `hero` | 940×564 | DB のバックアップ手順 | OG 画像（検索エンジン・SNS 向け）。下の 8 枚は、B の組みの時の物で、今のページは使わない |
| `hero-short` | 940×484 | 同じ | 同じ（背の低い画面。高さ 879px 以下） |
| `wide` | 1320×564 | 同じ | 幅 1001〜1339px の画面（窓を全幅に置く） |
| `wide-short` | 1320×504 | 同じ | 同じ（高さ 820px 以下） |
| `phone` | 760×600 | 同じ | 幅 760px 以下。本文の欄だけを切り抜く |
| `phone-steps` | 760×600 | 同じ。カーソルを「## 手順」へ | 対照表の 1・2 行目（幅 760px 以下） |
| `steps` | 1000×920 | 同じ。カーソルを「## 手順」へ | 対照表の 1 行目（見出しとチェックリスト）と 2 行目（コードブロック） |
| `vars` | 1000×920 | 同じ。コードブロックのコピーを押す | 対照表の 2 行目の、変数付きコピーの窓 |
| `diagram` | 1000×920 | デプロイの流れ | 対照表の 3 行目（流れ図と数式） |

決めた値と理由:

- `fig`・`fig-*`・`vars-filled` は、窓 1128×888、一覧の幅は既定。図 1 の大きさで、動く画面も、この大きさで組んで縮める（`site/src/data/shots.ts` の `FIG_W`・`FIG_H`。絵と動く画面で、部品の場所がずれない）。
- `fig-*` は、`fig` と同じ画面から 1 手だけ動かした所。押す所は、2 つ目の手順（`steps-fig-*.2.txt`）の `cclick`（拡大率 1.25 の画像の px）。動く画面の同じ操作（`site/demo/control.js` の `jadeDemo.run`）と、押す物を合わせてある。
- `fig-panel` は、押した後 3 秒待つ。情報パネルが開くと、本文の欄が狭くなり、表を組み直すため。待っても、表の字は語の途中で折れたまま（「/back up/pr od」）。Rust 版の不具合として報告した（Electron 版は `renderer/style.css` 783〜800 行で、折らずに横に送る）。
- `vars-filled` は、`vars` と同じく変数の値を `user=backup`・`db=app` にしておく（`varValues`。Rust 版は、名前ごとに前の値を覚える。`apps/jade-gpui/src/ui_state.rs` 62 行）。図 3 の手順 3（コピーされた文字）と、値を合わせるため。
- `phone-*` は、窓 784 にする。Rust 版の窓は、幅 760px より狭くできない。サイドバーを 340px にして、本文の欄だけを切り抜く。`phone-side` は、高さを 744 にして、歯車からタグの欄の下までが、窓に収まるようにした。

- `wide-short` は、ステータスの欄を 104px にする（`sidePaneHeights.status`）。既定の高さでは、一覧の欄の下の端に、次の行の上半分がのぞく。
- `phone` と `phone-steps` は、サイドバーを 340px にする（`sidebarWidth`）。本文の欄が、窓の 351〜747px に来て、スマホの幅の切り抜き（396px）がちょうど入る。
- `vars` は、変数の値を `user=backup`・`db=app` にしておく（`varValues`）。`host` は、メモに書いてある既定値（`db01.example.com`）のまま。
- `vars` の 2 つ目の手順（`steps-vars.2.txt`）は、コピーのボタンを位置で押す（`cclick 1180 478`。拡大率 1.25 の画像の px）。`take.ps1` は、押す前に、1 つ目の手順の最後の画像の大きさが、`ui-vars.json` の窓の大きさと合うかを確かめる。

## コマンドプロンプトと Jade の節の絵（`cmd/`）

最初の節の下の「コマンドプロンプトと Jade」の節（`site/src/components/CmdPair.tsx`）の右の窓の絵 4 枚（`cmd-0`〜`cmd-3`）は、別の台本 `cmd/take.ps1` で撮ります。左のコマンドプロンプトの `echo` が 1 行足すたびに、Jade がファイルを読み直して（`help.md` の「外部での変更」。0.4 秒ごと）見た目で出す所を、本当に Jade に読み直させて撮るためです。

```powershell
powershell -NoProfile -File site\shots-src\cmd\take.ps1
```

- 一時の Vault に `cmd/作業メモ.md` の 1 行目だけを置いて起動し、メモを開いて、本文の終わり（空の最後の行）にカーソルを置いて `cmd-0` を撮る。続けて、`drive.ps1` が写した Vault のコピーのファイルに 2 行目から 1 行ずつ足し（`echo >>` と同じく UTF-8・CRLF）、読み直しを待って `cmd-1`〜`cmd-3` を撮る。
- 窓は 760×480（Rust 版の窓の最小）。左のペイン（`showSidebar: false`）と情報パネル（`showPanel: false`）を閉じる（`cmd/ui.json`）。
- カーソルは、空の最後の行に置く。カーソルのある行は Markdown の記号が出るので、書いた行の外に置かないと、見出しが `## ` ごと写る。
- 行は `cmd/作業メモ.md` から取る。ページも、ビルドの時に同じファイルを読む（`site/src/data/cmd.ts`）ので、左の字と右の絵がずれない。
- 期待される結果: 「`cmd-<番号>.png ← <撮った元の画像>`」が 4 行出て、`site\public\shots\cmd-0.png`〜`cmd-3.png`（950×600）が置き換わる。
- 2026-12-12 に撮った時は、この作業ツリーに `target\release\jade-gpui.exe` が無かったので、本体の作業ツリーで 2026-12-11 19:08 に作った exe を一時の場所に写し、`-ExePath` で渡した。
