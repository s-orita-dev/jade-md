# 実装計画（引き継ぎ用）

jade-rs（GPUI 版 Jade）を、Electron 版 Jade の**完全上位互換**にするための計画と、作業の進め方。
別のセッション・別の PC で続きを始めるときは、最初にこのファイルと [PARITY.md](PARITY.md) を読む。

最終更新: 2026-11-27（M0・M1・M2 まで済み。次は M3）

---

## 1. 最初に読むもの

| もの | 中身 |
|---|---|
| [PARITY.md](PARITY.md) | Electron 版との機能の対応表。**進み具合の正本**。機能を足したら必ず更新する |
| このファイル | 進め方・残りの順番・作りの上の注意 |
| Electron 版の `renderer/help.md` | 仕様の出典（ユーザー向けのヘルプ。全機能が書いてある） |
| Electron 版の `renderer/*.js` | 細かい動きの出典。各機能を作る前に、対応するファイルを読んで同じ動きにする（下の表） |

### Electron 版の置き場所（PC によって違うが、同じリポジトリ）

- `C:\projects\Jade`（もう一方の PC）
- `D:\projects\mytools\KnowledgeMemo`（2026-11-27 に作業した PC）

パスの食い違いは不具合ではない。jade-napi の比較テストは環境変数 `JADE_DIR` で場所を指す。

---

## 2. 作業の進め方（守ること）

1. **応答は日本語で、「Mr.s-ori」から始める**（ユーザーの決まり）。
2. **大きな変更（編集欄の作り変えなど）の前は、方針を示して承認を取る。** 小さな機能は、順番どおりに進めてよい。
3. **1 機能 1 コミット。** コミットの前に、次の 3 つを必ず通す。
   ```powershell
   cargo fmt --all
   cargo clippy --workspace --all-targets
   cargo test --workspace
   ```
   clippy の警告も 0 にする。
4. 機能を足したら [PARITY.md](PARITY.md) の行を「済」か「一部」にし、**Electron 版と変えた点・未対応の点を書く**。
5. コミットメッセージは日本語。1 行目に何をしたか、本文に Electron 版との対応と違いを書く。末尾に次の行を付ける。
   ```
   Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>
   ```
6. **プッシュは、ユーザーに言われたときだけ**（`main` へ直接。これまでの履歴もそう）。
7. コードのコメントは日本語で書く。既存のコメントの言い回し（「〜する」「〜は〜」の平易な書き方）に合わせる。
8. GPUI に依存しない部分（文字の処理・範囲の計算）は、別のモジュールに分けて単体テストを書く。
   これまでの例: `editor/indent.rs`・`editor/fold.rs`・`editor/table_edit.rs`・`editor/transform.rs`・`highlight.rs`。
   GPUI につなぐ部分は、`editor/table_ops.rs`・`editor/cell_edit.rs` のように別のファイルに置く。

### 環境（新しい PC のとき）

- Rust（MSVC 版 stable）と VS Build Tools（C++）が要る。無ければ、ユーザーに確かめてから次で入れる。
  ```powershell
  winget install --id Rustlang.Rustup -e
  ```
  ```powershell
  winget install --id Microsoft.VisualStudio.2022.BuildTools -e --override "--quiet --wait --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"
  ```
- PowerShell では `cargo` に PATH が通っていないことがある。そのときはコマンドの前に、次を付ける。
  ```powershell
  $env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"
  ```
- jade-rs のコミットの名前は、リポジトリだけ `s-orita-dev` にしている。新しく clone したら、次で設定する（ユーザーに確かめてから）。
  ```powershell
  git config --local user.name s-orita-dev
  ```
  ```powershell
  git config --local user.email <自分のメールアドレス>
  ```
- GitHub は `gh` でログイン済みのものを使う（`gh auth setup-git` 済みなら `git push` がそのまま使える）。
- 初回の `cargo build` は GPUI の依存が多く、10 分以上かかる。バックグラウンドで実行する。
- PowerShell 5.1 で `.ps1` を書くときは BOM 付き UTF-8 にする（無いと日本語が化けて読めない）。
  `Set-Content -Encoding utf8` は BOM を付けるので、`.rs` には使わない（`[IO.File]::WriteAllText` で BOM なし）。

### 画面での確認

このセッションでは画面を操作する道具が使えず、**画面での動作確認ができていない**（起動して落ちないことだけ確かめた）。
道具が使えるセッションなら、下の「未確認」の項目を最初に確かめる。使えなければ、ユーザーに試してもらう。

```powershell
cargo run --release -p jade-gpui -- D:\Vault
```

---

## 3. ここまでに済んだこと（2026-11-27）

| コミット | 内容 |
|---|---|
| `8f8c51c` | PARITY.md を PC に依存しない書き方にし、help.md から漏れていた 10 項目を足した |
| `4ca60ec` | `app.rs`（4245 行）を `app/` の 10 ファイルに分けた（動きは同じ） |
| `7b227a7` | `editor/mod.rs`（2535 行）を役割ごとのファイルに分けた（動きは同じ） |
| `e4c2de5` | 行の変換（並べ替え・重複の削除・JSON の整形 / 1 行に）。`jade_core::collate`（ICU の日本語の読み順）を足した |
| `45976ca` | Tab / Shift+Tab を Electron 版と同じに（複数行・リストの入れ子・番号の振り直し） |
| `5792803` | コードブロックの色付け（25 言語・8 種類の色。自前の字句解析 `highlight.rs`） |
| `e800ad9` | 複数カーソル・矩形選択（Ctrl+D・Ctrl+Shift+L・Alt+クリック・Ctrl+Alt+↑↓・Shift+Alt+ドラッグ） |
| `d3ee170` | 見出し・コールアウトの折りたたみ |
| `d1fe449` | 表の編集（セルの移動・行と列の操作・並べ替え・Excel の貼り付け） |
| `12b2b1d` | 表示中の表のセルでの編集・表の右クリックのメニュー・`/表` の大きさの選択 |
| `61622d9` | 画像の貼り付け・ドロップ（一時置き場 → 保存でメモの `images/` へ。DIB は Windows の API で読む） |
| `bd5f007` | 画像をカーソルがあっても画像のまま見せる・幅のつまみ・右クリックのメニュー |
| `3c54114` | 画像のコピー（PNG と DIB。SVG は resvg で 2 倍・白地） |
| `7f88aa1` | 画像の拡大表示（`pan_zoom.rs`・`editor/lightbox.rs`）と「見えている範囲をコピー」 |
| `6a9d6c1` | 文の途中の画像 |
| `1ca3f5f` | ファイルのドロップでリンクを入れる・文字を選んで URL を貼るとリンク |
| `2440f43` | ファイルへのリンク・本文に書いたパス・ほかのメモへのリンクを開く（`href.rs`） |
| `a7e40ef` | タイトルの下のタグ欄（`app/tag_field.rs`・`jade_core::frontmatter::with_tags`） |
| `f6dddc3` | 脚注 |
| `79168ac` | エスケープ |
| `d1a1244` | コードブロックのコピーボタン |
| `0cfc07d` | 変数付きコピー（`vars.rs`・`editor/vars_dialog.rs`。入力欄の伏せ字も足した） |
| `19e561a` | 行番号・カーソルのある行の強調（Electron 版の設定を読む） |
| `24c0650` | 表示中の表のセルの中の書式・列の寄せ方 |
| `2f1a1f0` | 表のセルの伏せ字・セルのコピーボタン |
| `ee30144` | 未保存の下書きの復元（`app/drafts.rs`。閉じるときの確認をやめた） |
| `c7d8b27` | 書式ツールバー（Electron 版の設定を読む） |
| `1de020a` | タグの名前の変更・ステータスの変更の「元に戻す」（`app/undo.rs`）・子のタグを含めるかの選択 |
| `2949a47` | 複数カーソルで書式・行の操作・Tab もすべての選択に（`Editor::edit_all`） |

テストは 179 件（jade-gpui）。`e1f18aa` までは `origin/main` にプッシュ済み。

### 画面で未確認のもの（最初に確かめる）

- 複数カーソル: 日本語入力で複数のカーソルに入れたとき、Shift+Alt+ドラッグ、キーの割り当ての衝突 → 2026-11-28 Shift+Alt+ドラッグは確認済み（3 行を矩形に選び、打った文字が各行に入る）。キーの割り当ての衝突は、同じ文脈で重なる割り当てが無いことを確かめた（Ctrl+K は本文ではリンク、本文の外では検索に移る。意図どおり）。日本語入力は人の手で確かめる
- 折りたたみ: ▾ のクリック、畳んだ所を矢印で飛び越えること → 2026-11-27 ▾ のクリックと ↓ での飛び越えは確認済み（確認用のメモの見出しA を畳み、↓ で見出しB へ）。Ctrl+Shift+[ が効かなかったのはアプリの割り当ての誤り（GPUI は Shift と記号のキーを `ctrl-{` の形で受ける）で、直して 2026-11-27 に drive から Ctrl+Shift+[ / ] と Ctrl+Shift+7 が効くことを確かめた（`.audit/verify/20261127-204915/`）
- 表: Shift+Enter・Shift+Alt+←→、セルでの入力（**日本語入力の Enter が変換の確定だけで済み、セルの確定にならないか**）、`/表` のマス目 → 2026-11-27 Shift+Enter は確認済み（表の下の空行の後ろに行を足し、そこへ移る。Electron 版の `exitTableBelow` と同じ）。ほかは未確認。2026-11-28 Shift+Alt+←→↑↓・Alt+↑ は Electron 版と同じ結果を確かめた。カーソルが表に入ったとき表の 1 行だけ記号になっていたのを `43f2f11` で直した。`/表` の候補とマス目が描かれなかったのを `181bf53` で直した（マス目の結果は Electron 版と同じ 4 列 × 3 行）。セルでの日本語入力は人の手で確かめる
- コードの色付け・行の変換・Tab の字下げの見た目 → 2026-11-27 コードの色付け（rust。キーワード・数字・コメント）は確認済み。行の変換・Tab の字下げは未確認。2026-11-28 行の変換（並べ替え）と Tab の字下げ（ふつうの 2 行・行の途中・リストの 2 行）は Electron 版と同じ結果を確かめた
- 画像: Ctrl+V（Snipping Tool・PrintScreen・ブラウザーの画像のコピー・Excel のセルは表になるか）、エクスプローラーからのドロップの位置、保存で `images/` へ移ること → 2026-11-28 クリップボードのビットマップ（Snipping Tool・PrintScreen と同じ形）の Ctrl+V と、保存で `images/` へ移ることは確認済み（書き方は Electron 版と同じ `![画像](images/<時刻>-<6 文字>.png)`）。ほかのアプリからの貼り付けとエクスプローラーからのドロップは人の手で確かめる
- 画像の表示: カーソルが画像の行にあるときの縦の線、つまみのドラッグ、右クリックのメニュー、「記号を表示して編集」から行を離れたら画像に戻ること、文の途中の画像の並び → 2026-11-28 すべて確認済み（つまみのドラッグで `![青|240](…)` と書かれる）
- 拡大表示: Ctrl+ホイール（本文の拡大にならないこと）・ドラッグ・Esc・画像の外のクリック、「画像をコピー」を Excel・Teams・ペイントに貼れるか → 2026-11-28 Ctrl+ホイール（画像だけ 173% になり本文は変わらない）・ドラッグ・Esc・画像の外のクリックは確認済み。ほかのアプリへの貼り付けは人の手で確かめる
- リンク: ファイルのドロップで入れたリンク・本文の `D:\…` の Ctrl+クリックで開くこと（.exe はフォルダが開くこと） → 2026-11-28 本文のパスの Ctrl+クリックは確認済み（.txt は OS に開かせ、.exe は動かさずフォルダを開いてファイルを選ぶ）。ファイルのドロップは人の手で確かめる
- タグ欄: × と「+ タグ」（日本語入力の Enter で、変換の確定だけで済むか） → 2026-11-28 × と「+ タグ」は確認済み（frontmatter がすぐ書かれる）。日本語入力の Enter は人の手で確かめる
- 脚注の番号のクリック・エスケープの見た目・行番号・書式ツールバー（Electron 版の設定でオンにして） → 2026-11-27 エスケープの見た目（`\*星\*` が斜体にならず `*星*` と出る）は確認済み。行番号と書式ツールバーも確認済み（設定画面の「本文」でオンにすると本文に出て、ui-state.json の prefs に `lineNumbers`・`formatBar` が入る）。脚注の番号のクリックは未確認。2026-11-28 脚注の番号のクリックで説明の行へ移ることを確かめた
- 変数付きコピーの窓（Tab・Esc・伏せ字）・表のセルのコピーボタン・伏せ字のセルの編集 → 2026-11-28 Tab・Shift+Tab・Esc・伏せ字（パスワードの欄と見本）、セルのコピーボタン、伏せ字のセルの編集は確認済み。選択肢がキーボードで選べなかったのを `8af55cb` で直した
- 下書き: 未保存のまま閉じて開き直すとタブが戻ること → 2026-11-27 確認済み（ウィンドウを閉じる操作で終わらせて起動し直すと、未保存の印つきのタブと書いた行が戻る。ディスクのファイルは変わらない）
- 複数カーソルで Ctrl+B・Tab・Alt+↑↓ → 2026-11-27 Ctrl+D で 2 か所を選んで Ctrl+B・Tab・Alt+↓ は確認済み（Ctrl+B で両方が `**本文**` に、Tab で両方の項目が入れ子に、Alt+↓ で両方の行が 1 行下がった）。Alt+↑ は未確認。2026-11-28 隣り合う 2 行で Alt+↑ が 1 行しか動かなかったのを `4ae4e8c` で直した

---

## 4. 残りの計画

**2026-11-27 から、M3 以降の順番と各単位の完了条件は [superset-plan.md](superset-plan.md) に従う。** 下の M3〜M5 の表は、出典のファイルを引くための一覧として残す。

PARITY.md の「未」「一部」の行をすべて「済」にする。順番は次のとおり（ユーザーの承認済み: M1 → M2 → M3 → M4 → M5）。
各項目の「出典」は Electron 版の `renderer/` のファイル（`main/` は明記）。

### M1 編集の仕上げ（すべて済。HTML ブロックは M4 へ移した）

| 項目 | 出典 | メモ |
|---|---|---|
| ~~画像の貼り付け・ドロップ（`images/` に英数字の名前で置く）~~ **済** | `imagepaste.js`・`main/clipboard.js`・`main/imageref.js` | 保存前のメモは `%APPDATA%\Jade\images\` に一時置き |
| ~~画像の幅のつまみ・拡大表示（ホイール・ドラッグ・Esc）・コピー~~ **済** | `images.js`・`panzoom.js`・`imagecopy.js` | 文の途中の画像の表示も |
| ~~ファイルのドロップ（リンクを入れる）・選択して URL を貼るとリンク~~ **済** | `links.js`・`editor.js` | |
| ~~ファイルへのリンク（`file:`・本文の `D:\…` のパス）を開く・メモへのリンク（`other.md`）を開く~~ **済** | `links.js` の openHref・`main/` の openLink | プログラムのファイルは開かず、フォルダを開くだけ（Electron 版と同じ）。今は http・https・mailto だけ開ける |
| ~~タイトルの下のタグ欄（× で外す・「+ タグ」。frontmatter をすぐ書く）~~ **済** | `tagfield.js`・`statusedit.js` | frontmatter の書き戻しは `jade_core::frontmatter`。本文の未保存の変更には触れない |
| ~~脚注（上付きの番号・クリックで説明へ）~~ **済** | `footnote.js` | |
| ~~エスケープ（`\*` を記号にしない）~~ **済** | `livepreview.js` | `inline.rs` の書式の判定に足す |
| ~~HTML ブロックの表示（`<script>` などは取り除く）~~ **M4 へ移した**（2026-11-27 ユーザーの承認。GPUI に HTML を描く仕組みが無いので、Mermaid・数式と同じ WebView2 で描く。それまでは文字のまま） | `htmlblock.js`・`sanitize.js` | 行頭から書いた、空行を挟まないまとまりだけ |
| ~~コードブロックのコピーボタン~~ **済** | `codeblock.js` | |
| ~~変数付きコピー（`{{名前}}`・`{{名前=既定値}}`・`{{名前:A\|B}}`）~~ **済** | `vars.js` | コピーのときに値を聞く小さな窓 |
| ~~表のセルの伏せ字（伏せたまま編集・コピーボタン）~~ **済** | `secrets.js`・`secretfield.js`・`table.js` | |
| ~~表示中の表のセルの中の書式・寄せ方（`:---:`）~~ **済** | `table.js` | 今は文字のまま・左寄せ |
| ~~未保存の下書きの復元（再起動しても残る）~~ **済** | `drafts.js`・`state.js` | `%APPDATA%\jade-gpui\ui-state.json` に持つ |
| ~~行番号・カーソルのある行の強調~~ **済（描画。切り替えは M3）** | `editor.js`・`prefs.js` | 設定は M3 の設定画面で切り替え。先に描画だけ |
| ~~書式ツールバー~~ **済（描画。切り替えは M3）** | `format.js` | 設定で出す（既定はオフ） |
| ~~複数カーソルで、行の操作・書式・Tab もすべての選択に効かせる~~ **済**（表の中の操作・挿入・行の変換は主のカーソルだけ） | `edittools.js`（CodeMirror の動き） | 今は主のカーソルだけ（PARITY.md に記載） |
| ~~タグの名前の変更の「元に戻す」・子のタグを含めるかの選択~~ **済**（ステータスの変更の「元に戻す」も。メモの名前の変更・移動の「元に戻す」は Electron 版にも無いので作らない） | `tagrename.js`・`list.js` | |

### M2 ファイル・データ（すべて済）

| 項目 | 出典 |
|---|---|
| ~~フォルダの追加・削除の画面（ドライブ直下は開かず、その中の `Jade` を使うか確かめる）~~ **済**（jade-gpui の ui-state.json に覚える。ユーザーの決定） | `list.js`・`main/vault.js` |
| ~~読み込みのキャッシュ（起動の高速化）・読み込み中の件数の表示~~ **済**（`scan_cache.rs`） | `main/memocache.js`・`vault.js` |
| ~~並び順（名前・更新日時）・日本語の読み順（`jade_core::collate` を使う）・隠したフォルダ・開閉の記憶~~ **済** | `list.js`・`folders.js` |
| ~~メモの移動（ドラッグ・メニュー）~~ **済**（Electron 版もメニューだけ。ドラッグは無い） | `list.js` |
| ~~テンプレート（`%date%`・`%time%`・`%title%`）~~ **済**（設定は Electron 版を読む。下書きに frontmatter・名前を残すのは未） | `templates.js` |
| ~~メモ以外のファイル（画像のタブ・既定のアプリで開く・プログラムは実行しない）~~ **済**（画像のタブは編集欄の画像の形。ユーザーの決定。名前での検索・右クリックのメニューは未） | `main/files.js`・`list.js` |
| ~~取込・書出（フォルダごと、画像も）~~ **済** | `importer.js`・`export.js` |
| ~~AI 向けの書式ガイド（`AGENTS.md`・`CLAUDE.md` を置く）~~ **済**（ガイドは `assets/ai-guide.md`。Electron 版を直したら写す） | `main/vault.js` などで `AGENTS` を探す |
| ~~Box.com で表示・Box のリンクをコピー~~ **済**（`box_link.rs`。SQLite は rusqlite。ユーザーの決定） | `main/box.js` |

### M3 画面

| 項目 | 出典 |
|---|---|
| 設定画面（外観・本文・メモとタブ・一覧・ウィンドウ・情報）。**Electron 版の設定を読むだけの今の作りから、jade-gpui が自分で持つ形へ移す**（初回は Electron 版の設定を引き継ぐ）。**進行中**: 持ち方（`prefs.rs`）・画面の枠と今効く項目（`pref_items.rs`・`app/settings.rs`）は済。文字の設定（大きさ・行間・本文の幅・折り返し）も済。残り: 新規メモの保存先・初期タイトル・最初に開くもの。ほかの項目はその機能と一緒に | `prefs.js`・`state.js` |
| すべてのテーマ・形（窓枠 / ブロック / Ledger）・書式の色と配色・すりガラス | `themes.css`・`shapes.css`・`mdcolors.js`・`themelist.js`・`main/glass.js` |
| ヘルプのタブ（F1。help.md をメモと同じ描き方で出す） | `help.js` |
| 共有モード（F5） | `share.js` |
| タブのドラッグ（並べ替え・分割）・仕切りの幅・分割の記憶 | `panes.js` |
| 常駐・トレイ・呼び出しキー（Ctrl+Shift+Space） | `main/window.js` |
| 更新の確認（社内の共有フォルダ） | `updates.js`・`main/updates.js` |
| リンクのプレビューの窓の題のクリックで開く・プレビューの設定 | `linkpreview.js` |
| ホーム画面の更新時刻・フォルダの表示 | `home.js` |

### M4 図・数式・PDF（先に調査）

- Rust だけでは Mermaid を Electron 版と同じに描けない。**第一候補は、見えない WebView2 で Mermaid と KaTeX を SVG にし、resvg で画像にする方法。** PDF と印刷も WebView2 の印刷機能で作れるので、同じ仕組みにまとめる。
- 先に小さな検証（`spikes/` に置く）をして、ユーザーに方針の承認を取ってから作る。
- 作るもの: Mermaid の表示、数式（`$…$`・`$$`）、**HTML ブロックの表示（M1 から移した。`<script>`・`on〜` 属性・`style` などは取り除く。出典は `htmlblock.js`・`sanitize.js`）**、HTML 出力への画像・図・数式の埋め込み、PDF・印刷。出典は `mermaid.js`・`math.js`・`exporthtml.js`・`export.js`。

### M5 乗り換え

- PARITY.md がすべて「済」かを確かめる
- 2 万件のフォルダで速さを測る（`cargo run --release -p jade-core --example vault_stats`）
- Electron 版のデータ（`%APPDATA%\Jade`）を引き継ぐ
- インストーラーを作って配る（Electron 版の `docs/distribution.md` に合わせる）

---

## 5. 作りの上の注意（ここまでで決めたこと）

### 編集欄（`apps/jade-gpui/src/editor/`）

- **カーソル**: 主のカーソル `selection` と、足したカーソル `extra`。`edit_with`（1 か所の編集）は足したカーソルを消す。
  すべてのカーソルで編集するときは `edit_each`、すべてを動かすときは `move_each` を使う。
  まとめた編集は `Buffer::replace_many` で 1 回の元に戻すにする。位置の計算は `buffer::plan_edits`（テストあり）。
- **本文を丸ごと読み直すとき**（他のアプリでの更新など）は、`extra`・`cell_edit`・`table_pick` を消す（古い位置のまま残ると範囲外で落ちる）。
- **折りたたみ**: `folds`（畳んだ行の番号）を持ち、`relayout` で行の増減の分だけずらす。描くたびに `fold::hidden_lines` で畳めなくなったものを外し、カーソルのある行を隠していれば開く。
- **キーの割り当ての名前**: ふだんは `Editor`。表のセルの編集中は `EditorCell`、`/表` のマス目を出している間は `TablePick` に切り替えて、編集欄の割り当てを外している（`render.rs`）。新しい「小さな窓」を足すときも同じ方法を使う。
- **表**: `DocLine::table` で表の行を見分ける（`doc::layout_with` が作る）。表の行は `|` で始まる行だけ（GFM より狭い。表示と同じ判定にそろえている）。
- **コードの色付け**: `doc::layout_with` がコードブロックごとに `highlight::highlight` を呼び、`DocLine::syntax` に入れる。
- コマンドパレットのコマンドは `palette.rs` の `COMMANDS`。表の中だけのものは `needs_table`。
- **画像**: 表示と操作は `editor/image_view.rs`（状態は `image_ui`。本文を読み直すときは作り直す）、拡大表示は `editor/lightbox.rs`（開いている間はキーの割り当ての名前を `Lightbox` にし、＋ − 0 1 は打った文字で受ける。アプリの Ctrl+ホイールは `editor::lightbox_open()` を見て止める）。貼り付け・保存の規則は `image_store.rs`、コピーは `image_copy.rs`。
- **クリップボード**: GPUI が扱わない形式（DIB の読み書き・画像と一緒にある文字）は `win_clip.rs` で Windows の API を直接使う。

### アプリ（`apps/jade-gpui/src/app/`）

- `JadeApp` の `impl` を役割ごとのファイルに分けている（`loading`・`open`・`view_state`・`quick`・`render`・`menus`・`panes`・`history`・`rename`）。子のモジュールから呼ぶメソッドは `pub(super)`。

### jade-core

- 日本語の読み順は `jade_core::collate::compare`（Electron 版の `Intl.Collator('ja', { numeric: true })` と同じ ICU の規則）。一覧の並びにも使う。

---

## 6. 次のセッションでの始め方（例）

1. このファイルと PARITY.md を読む。
2. `git pull` で最新にし、`cargo test --workspace` が通ることを確かめる。
3. 画面を操作できるなら、「3. 画面で未確認のもの」を確かめる。不具合があれば先に直す。
4. 「4. 残りの計画」の M1 の表の上から順に進める。各項目は、出典のファイルを読んでから作る。
5. 1 つ終わるごとに、テスト・clippy・PARITY.md の更新・コミット。区切りでユーザーに報告する。

---

## 7. フォルダの右クリックの「再読み込み」（2026-12-08。jade-rs だけ）

**目的**: Box Drive の中のフォルダを開いたとき、後から遅れて同期されたファイルが一覧に出ないことがある（エクスプローラーでも同じ）。
変更の知らせ（フォルダの監視）が来ない場所では、窓を切り替える（ウィンドウに戻ったときの読み直し）まで出なかった。
フォルダの行・ルートの行の右クリックから、手で読み直せるようにする。

**作り**:
- 右クリックの項目: `app/folder_ops.rs` の `folder_entries` で、「エクスプローラーで開く」のすぐ上（同じ区切りの組の先頭）に「再読み込み」
  （`FolderAct::Reload`。アイコンは lucide の refresh-cw で、`icons_gen.rs` の末尾。Electron 版の icons.js に無いので、`tools/gen-themes.mjs` の `JADE_RS_ICONS` から足す）。
  Electron 版には無い項目なので、メニューの突き合わせのテストは「Electron 版の並びに、決まった場所へ足したもの」と比べる。
- 押したら `start_loading` で全ルートを読み直す（フォルダごとには絞らない。読み直しはルート単位で、ScanCache が更新日時と大きさの同じファイルを読まない）。
  Box の .md は「中身はクラウドだけ」の状態なので、変わっていないファイルを読まないことが大事（全部を取りにいかせない）。
- 知らせ: 押した時点の読み直しの番号から「押した後に始まる読み直しの番号」を決め（`busy.rs` の `reload_to_wait`。読み直しの最中なら次の番号）、
  その番号以上の読み直しが終わったら「「<フォルダ名>」を読み直しました」を出す（`loading.rs`）。押す前に始まっていた読み直しの結果では言わない。
  続けて押したら、最後に押したフォルダの名前で 1 回だけ知らせる。

**テスト**:
- 単体: `folder_entries` の並び（フォルダ・ルート・Box の中のフォルダで、「再読み込み」が「エクスプローラーで開く」の直前）、Electron 版の並びとの突き合わせ。
- E2E `tools/e2e/cases/folder-reload.test.mjs`: `JADE_E2E_NO_WATCH=1`（E2E のときだけ、監視を止める）で変更の知らせが来ない場所を作り、
  足したメモが待っても出ないこと → フォルダの行・ルートの行の「再読み込み」で出て、知らせが出ること、変わっていないメモは読まないこと（状態 `watch.last_reread`）、
  読み直しの最中に押したとき、押す前の読み直しの終わりでは知らせないこと。
