---
name: verify
description: jade-gpui（GPUI 版 Jade、Windows のデスクトップアプリ）を release 版で起動し、キー・文字・クリックを送り、ウィンドウの画像を撮って、機能が画面で動くことを確かめる。computer-use が無くても PowerShell だけで動く。機能を足した・直したあとの「画面」の確認（docs/superset-plan.md の 3 章）に使う。
---

# jade-gpui を画面で確かめる

道具は `.claude/skills/verify/scripts/drive.ps1` の 1 本だけ。PowerShell から Win32 API を呼んで操作する。
実 Vault（`%USERPROFILE%\Documents\Vault`）は開かない。一時フォルダのコピーを開く。
`APPDATA` と `LOCALAPPDATA` を一時フォルダに向けて起動するので、ユーザーの設定・下書き・履歴・キャッシュに触れない。

コマンドはリポジトリのルートで実行する。以下では次の 1 行を `drive` と書く。

```powershell
powershell -NoProfile -File .claude\skills\verify\scripts\drive.ps1
```

## 起動

1. ユーザーが jade-gpui を使っていないかを確かめる。`Get-Process jade-gpui` で出たプロセスは、ユーザーのものかもしれないので止めない。release 版の exe が使用中でビルドできないときは、ユーザーに閉じてもらう。
2. release 版をビルドする。初回は 10 分以上かかるので、バックグラウンドで実行する。
   ```powershell
   cargo build --release -p jade-gpui
   ```
3. 起動する。ウィンドウが出て、一覧の読み込みに 2 秒待ってから戻る。
   ```powershell
   drive launch
   ```
   別の Vault を開くときは `-Vault <フォルダ>` を付ける。中身はコピーされる。
   フォルダを 1 つも開いていない状態（ようこそ画面）を見るときは `-NoVault` を付ける。
4. `drive shot start` で画像を撮る。出力された PNG のパスを Read で開き、左に一覧、右に本文の欄が出ていれば使える状態である。

位置で押す手（`click`・`rclick`・`drag`・`move`・`mdown`・`cclick`・`crclick`・`cdclick`・`wheel`）は、押す位置が Jade の窓の四角の外なら、押さずに止まる（`point-guard.ps1`。2026-12-02 に、前の撮りの寸法で書いた `mdown` を、ユーザーが縮めた窓の外で押した。テストは `tools\test-drive-bounds.ps1`）。位置で押す前に、同じ `run` の中で `cshot` を撮って大きさを見直す。

ユーザーに試してもらう窓は `drive launch -Hold` で起動する。この窓には `run`・`keys`・`text`・`click` が入力を送らず、理由を出して止まる（`stop` で外れる）。自分で確かめるときは、`launch` の出力に「起動しました: PID」があることを確かめてから入力を送る（「前の launch が残っています」で失敗したまま送ると、残っている窓に入る。2026-12-02 にユーザーの試しの窓へキーを入れた。テストは `tools\test-drive-hold.ps1`）。

閉じて開き直す動き（下書きの復元・画面の状態の記憶）は `drive relaunch` で確かめる。ウィンドウを閉じる操作（× と同じ）で終わらせ、同じ Vault のコピーと APPDATA で起動し直す。

同時に動かせるのは 1 つだけ。作業ツリーごとに状態のフォルダ（`%TEMP%\jade-verify-<短い名前>`）は分かれるが、画面とキーボードは 1 組しかないので、`launch` は画面の鍵（`%TEMP%\jade-verify-screen.lock`）を取れるまで待つ（120 分まで。待つ間は「画面を別の作業ツリーが使っています」と出る）。待つ作業は `%TEMP%\jade-verify-queue` に札を置き、待ち始めた順に鍵を取る（後から来た作業は割り込まない）。確かめ終わったら、すぐに `stop` で鍵を返す。鍵の持ち主のアプリが終わっていれば、古い鍵として外して進む。鍵を持ったまま 10 分この道具を使わなければ、待っている作業ツリーが持ち主のアプリを閉じて鍵を受け取る（そのときは「launch からやり直してください」と出るので、`launch` からやり直す）。鍵を持ったまま、長いビルドや返事待ちをしない。前の launch が残っていると、launch は止まる。

## 状態の確認（doctor）

様子がおかしいときは、最初に次を実行する。何も変えない。

```powershell
drive doctor
```

起動したプロセスが動いているか、ウィンドウの位置、使っている APPDATA が出る。

## 操作

| やりたいこと | コマンド |
|---|---|
| キーを押す | `drive keys "^n"`（Ctrl+N）。書き方は .NET の SendKeys と同じ。`^` は Ctrl、`+` は Shift、`%` は Alt、`{ENTER}`・`{TAB}`・`{ESC}`・`{F1}` |
| 文字を入れる | `drive text "日本語の文"` |
| クリックする | `drive click -X 300 -Y 200`。ウィンドウの左上からの物理ピクセル。shot の画像の位置と同じ |
| 画像を撮る | `drive shot <名前>`。`<名前>.png` を証拠のフォルダに残し、そのパスを出す |
| 窓の中身だけを撮る・押す | `drive run` の手順で `cshot <名前>`・`cclick <x> <y>`（中身の左上からの位置）。cshot は枠と影を除き、PrintWindow でウィンドウ自身に描かせるので、ほかの窓が重なっても写らない |
| 設定を決めて起動する | `drive launch -UiState <ファイル>`。起動の前に一時の APPDATA の `jade-gpui\ui-state.json` として置く（テーマ・形・窓の大きさなど。`tools/visual/run.ps1` が使う） |
| 手順をまとめて送る | `drive run <手順のファイル>`。1 行に 1 手で、`keys ^n`・`text 題`・`click 399 262`・`shot 名前`・`wait 500` と書く。`#` で始まる行は飛ばす。1 手ごとに drive を呼ぶと 1 手に数秒かかるので、3 手より多いときはこれを使う |
| 修飾キーを押しながら押す・ドラッグする | `run` の手順で `click 300 200 ctrl`（Ctrl+クリック）・`drag 100 200 300 260 shift+alt`（Shift+Alt+ドラッグ）。修飾キーは `ctrl`・`shift`・`alt` を `+` でつなぐ |
| ドラッグの途中を撮る | `run` の手順で `mdown <x> <y>`（左ボタンを押したまま）→ `move <x> <y>` を何回か → `cshot 名前` → `mup`（離す）。位置はウィンドウの左上から。途中の手が失敗しても、`mup` を書き忘れても、左ボタンは必ず離す（`held-button.ps1`。書き忘れは離してからエラーにする。テストは `tools\test-drive-release.ps1`） |
| 右クリック・ホイール | `run` の手順で `rclick <x> <y>`・`wheel <x> <y> <目盛り> [修飾キー]`（目盛りが正なら奥へ。`wheel 600 400 2 ctrl` で Ctrl+ホイール） |
| IME のキー・IME を通す文字 | `run` の手順で `scan <16 進のスキャンコード> …`（`29` は半角/全角、`79` は変換、`7B` は無変換、`1E` は A。実際のキーボードと同じに IME を通る。`text` は IME を通らない） |
| クリップボードに入れる | `run` の手順で `clipimage <PNG のパス>`（Snipping Tool・PrintScreen のコピーと同じビットマップ）・`cliptext <文字>`。続けて `keys ^v` で貼る |

Shift と数字・記号のキー（Ctrl+Shift+[・Ctrl+Shift+7 など）は、`drive keys "^+{[}"`・`drive keys "^+7"` のように SendKeys で送れば、実際のキーと同じに届く。GPUI はこの組み合わせを Shift 後の文字（`ctrl-{` など）で受けるので、アプリ側の割り当ては `editor::shifted_symbol_key` で作る（2026-11-27 に、`KeyBinding::new("ctrl-shift-[")` では実際のキーでも効かないことを確かめて直した）。

launch の出力をパイプ（`| Select-Object` など）に渡してよい。jade-gpui は ShellExecute で起動するので、呼び出し元のハンドルを受け継がない。

操作の前に、毎回ウィンドウを前に出す。ユーザーが同じ PC で別の作業をしていると、キーがそちらに入ることがあるので、操作の後に shot で確かめる。

ユーザーがキーやマウスを使っている間は、ウィンドウを前に出さずに待つ（最後の入力から 2 秒あくまで。1 回の呼び出しで合わせて 60 秒まで待ち、それを過ぎたら進む。待つ間は「ユーザーが操作しているので、手が止まるのを待ちます」と出る）。前に出すと、ユーザーの打った字がこのアプリに入り、こちらの送ったキーがユーザーのアプリに入るため。キー・クリック・画面からの撮影（shot）は、jade-gpui のウィンドウが一番前にあることを確かめてから送る。前に出せなければ、送らずにエラーで止まる（ユーザーが使っているアプリにキーが入るのを防ぐ）。それでも、手順の途中でユーザーが打ち始めると混ざる。検索欄などに覚えの無い字が入った画面は、証拠に使わず撮り直す。

クリックの位置は、直前の shot の画像から決める。拡大率が 100% でない PC でも、画像とクリックは同じ物理ピクセルでそろえてある。

### 決まった操作の例

- 新規メモを作る: `drive keys "^n"`。カーソルは本文に入る。本文の 1 行目がファイル名になる（`drive text "題"`、`drive keys "{ENTER}"`、`drive text "本文"` で `題.md` ができる）
- 保存する: `drive keys "^s"`
- Ctrl+P で開く: `drive keys "^p"` → `drive text "メモ名"` → `drive keys "{ENTER}"`
- コマンドパレット: `drive keys "^+p"`
- 設定: `drive keys "^,"`

## 証拠

- 証拠は `<リポジトリ>\.audit\verify\<起動した時刻>\` に残る。`.audit/` は `.git/info/exclude` で git から外してある。stop しても消えない。
- 操作の前と後の両方を撮る。最後の画面だけでは、操作が効いたかが分からない。
- ファイルに書く機能は、画面だけでなく、Vault のコピーの中のファイルも読んで確かめる。場所は launch の出力の「Vault のコピー」。
- 設定・下書き・タブの記憶は、launch の APPDATA の `jade-gpui\ui-state.json` を読んで確かめる。
- アプリの中の状態を直接書き換えて確かめない。ユーザーと同じ操作で確かめる。

## 後片付け

```powershell
drive stop
```

launch で起動した PID だけを止め、Vault のコピーと一時の APPDATA を消す。名前でプロセスを止めない。証拠のフォルダは残す。
確認が失敗したときも、必ず stop を実行してから次を始める。

## この道具でできないこと

- `drive text` での IME の変換（文字を直接送るので、IME を通らない）。この PC の IME の変換は、`run` の手順の `scan` で確かめる。この PC に無い IME（Google 日本語入力など）は、ユーザーに試してもらう。
- エクスプローラーからのファイルのドロップ（OLE のドラッグ）。ほかのアプリ（ブラウザー・Excel・Teams）とのコピー・貼り付け。ユーザーに試してもらう。
- 画面の外に出たウィンドウ、最小化したウィンドウの画像。shot はウィンドウを前に出してから撮る。

## 機能ごとの確かめ方

[features/README.md](features/README.md) に、機能ごとの手順と合格の条件がある。
