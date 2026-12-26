# 書き留め窓（X1）

ユーザーから見た機能: ほかのアプリの上に出したままにできる小さな窓に書き、Ctrl+Enter（Ctrl+S も）で Vault の一番上のフォルダに新しいメモとして保存する。保存すると窓は空に戻り、書くたびに新しいメモになる。Esc・× は隠すだけで、書きかけは残る。トレイのメニューの「書き留める」か、書き留め窓のキー（既定は「使わない」。本体が隠れていても効く）で出す・隠す。設定画面の「ウィンドウ」の「常駐」で、書き留め窓のキーを選ぶ（Ctrl+Alt+N・使わない）。

## 動かし方

```powershell
drive launch   # 続けて、設定画面で「書き留め窓のキー」を Ctrl+Alt+N にする（既定は「使わない」なので、そのままではキーの行が NG になる）
powershell -NoProfile -File .claude\skills\verify\scripts\capture.ps1
drive relaunch
powershell -NoProfile -File .claude\skills\verify\scripts\capture.ps1 -Reopen
drive stop
```

`capture.ps1` は、別のアプリ（capture-front）を前にしてからトレイのメニューの「書き留める」を選び、窓の形（最前面・タスクバーに出ない）、別のアプリを前にしても上に見えること、文字が入ること、Ctrl+Enter の保存（Vault のコピーのファイルを読む）、空では保存しないこと、Esc で隠して書きかけが残ること、本体の一覧に出ること、本体を × で隠したまま Ctrl+Alt+N で出す・隠すこと、動かした位置と大きさを覚えることを順に確かめ、1 行ずつ `OK`・`NG` を出す。画像は証拠のフォルダに `capture-*.png` で残る（画面全体）。

トレイのメニューは、シェルと同じ知らせを tray-icon の隠しウィンドウへ送って出し、メニューの窓（`#32768`）の項目をクリックして選ぶ。前面が別のアプリのときは、矢印キーがメニューに届かないため。

## 合格の条件

- `capture.ps1` と `capture.ps1 -Reopen`（起動し直した後に、前と同じ位置と大きさに出る）の行がすべて `OK` （Ctrl+Shift+S の行は、ほかのアプリがそのキーを PC 全体で取っていると `SKIP` になる）
- 設定の「× を押したとき」を「終了する」にし、書き留め窓を一度開いてから本体を × で閉じると、プロセスが終わる
- `capture-2-typed.png` で、書き留め窓に入れた文字が見える
- `capture-3-saved.png` で欄が空になり、下に「「書き留めの確かめ」を保存しました」が出る。`capture-4-empty.png` で「空のメモは保存しません」
- `capture-5-reshown.png` で「書きかけ」が残っている。`capture-6-main-list.png` で、本体の検索に 2 件が出る
- 設定画面（`drive keys "^,"` → 左の「ウィンドウ」）に「書き留め窓のキー」が出る。Ctrl+Alt+N に変えると、ui-state.json の `prefs.captureHotkey` が `CommandOrControl+Alt+N` になり、Ctrl+Alt+N で出る。「使わない」に戻すと出ない
- 書き留め窓を出した後でも `resident.ps1` の行がすべて `OK`（本体の窓は `MainOf` で見分ける）

## この道具でできないこと

- IME の変換。ユーザーに試してもらう

## 道具の注意

書き留め窓（WS_EX_TOOLWINDOW）が出ていると、`Process.MainWindowHandle` がそちらを返すことがある。drive.ps1・resident.ps1・capture.ps1 は、本体の窓を `MainOf`（クラス `Zed::Window` で、WS_EX_TOOLWINDOW の無い窓）で探す。
