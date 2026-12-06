# tray-hotkey（S7 の下調べ）

GPUI 0.2.2 のウィンドウと一緒に、トレイへの常駐と、どのアプリの上でも効くホットキーが動くかを確かめた。使い捨ての検証アプリで、本体（`apps/`）には組み込んでいない。出典は Electron 版の `main/window.js`（`closeToTray`、`toggleWindow`、`applyHotkey`、`createTray`）。

## 結論

- 2 つの案は、どちらも GPUI と一緒に動いた。画面で確かめた 10 項目は、両案ともすべて通った。
- 推す案は **案 A（tray-icon と global-hotkey）**。理由は 3 つある。
  - コードが半分で、unsafe が無い。
  - エクスプローラーの再起動やアイコンの作り方を、クレートが受け持つ。
  - Electron 版の設定の値（`CommandOrControl+Shift+Space`）を、`HotKey::from_str` でそのまま読める。
- 案 A で増える依存は、小さなクレート 9 個である。重さは「依存の重さ」の節に示す。
- IME は自分では確かめられない。ユーザーに確かめてもらう項目として、最後の節に残す。

## 試し方

ルートのワークスペースには入れていない。この Cargo.toml は空の `[workspace]` を持つので、単独で build する。

```powershell
cd spikes/tray-hotkey
cargo build
target\debug\tray-hotkey.exe crates   # 案 A
target\debug\tray-hotkey.exe win32    # 案 B
```

起きたことは `%TEMP%\tray-hotkey-spike.log` に 1 行ずつ書く。

画面の確認の手順は `check.ps1` にまとめた。画面の鍵（`%TEMP%\jade-verify-screen.lock`）を取ってから画面を使い、終わったら返す。

```powershell
.\check.ps1 -Exe <tray-hotkey.exe> -Mode crates -Out <証拠のフォルダ>
```

## 作り

2 つの案の違いは、トレイとホットキーの知らせを `Cmd`（`Open`、`Toggle`、`Quit`）にしてチャネルへ送るところまでである。そこから先の処理（窓を隠す、出す、終わる）は、両案とも `main.rs` の同じコードを通る。

```mermaid
flowchart LR
  subgraph main[GPUI のメインスレッド]
    loop[GPUI のループ<br/>GetMessageW / DispatchMessageW]
    hidden[隠しウィンドウ<br/>案 A: クレートが作る<br/>案 B: 自分で作る]
    task[cx.spawn のタスク<br/>rx.next を待つ]
  end
  shell[Explorer のトレイ] -- WM_TRAY --> loop
  hk[RegisterHotKey] -- WM_HOTKEY --> loop
  loop --> hidden -- "Cmd を unbounded_send" --> task
  task -- "ShowWindow(SW_HIDE) / ShowWindow(SW_SHOW) + activate_window / cx.quit" --> win[GPUI の窓]
```

GPUI と組み合わせるうえで、次の事実が要になる。

- GPUI 0.2.2 の Windows のループは、`GetMessageW(None)` と `DispatchMessageW` だけで回る（`gpui-0.2.2/src/platform/windows/platform.rs:314`）。宛先の窓があるメッセージは、同じスレッドにある他の窓にも配られる。宛先の無いスレッド宛てのメッセージは、誰にも配られずに捨てられる。
  - そのため、トレイとホットキーは、GPUI のメインスレッド（`Application::run` のコールバックの中）で作った隠しウィンドウに届くようにする。別のスレッドも、別のループも要らない。
  - `RegisterHotKey(NULL, …)` のようにスレッド宛てにすると、知らせが届かない。案 B では、必ず自分の隠しウィンドウを渡す。
- × は `window.on_window_should_close` で止められる。`false` を返し、自分で `ShowWindow(hwnd, SW_HIDE)` する。GPUI 0.2.2 には窓を隠す API が無いので、HWND は `raw_window_handle::HasWindowHandle` から取る。
- 前に出すときは、`ShowWindow(SW_SHOW)` の後に `window.activate_window()` を呼ぶ。別のアプリが前にあると `SetForegroundWindow` は拒まれる。GPUI はこれを入力の真似で回避している（`platform/windows/window.rs:690`）。
- 出し直した後は `window.focus(&focus_handle)` で入力欄にフォーカスを戻す。

## 確かめたこと

2026-11-27 に、`check.ps1` で両案を同じ手順で確かめた。Windows 11（26200）、画面は 2560x1440 である。debug build（run5）と release build（run6-release）の両方で、結果は同じだった。

| 項目 | 案 A | 案 B | 確かめ方 |
|---|---|---|---|
| × で窓が隠れ、プロセスが残る | OK | OK | タイトルバーの × を本当にクリックした |
| トレイにアイコンが出る | OK | OK | ^ を開いた一覧を撮った（`2b-tray.png`） |
| 別のアプリが前のとき、ホットキーで隠した窓が前に出る | OK | OK | 別のアプリ（WinForms の窓）のタイトルバーをクリックして前に出し、Ctrl+Shift+Space を送った |
| 前面のときにホットキーを押すと隠れ、もう一度で出る | OK | OK | Electron 版の `toggleWindow` と同じ動き |
| 別のアプリの後ろにある窓が、ホットキーで前に出る | OK | OK | |
| トレイのメニューの「開く」で、隠した窓が前に出る | OK | OK | 下の注を参照 |
| トレイのメニューの「終了」でプロセスが終わる | OK | OK | 終わるときにアイコンとホットキーを片付ける |
| 出し直した後に、入力欄へキーが届く | OK | OK | メニューの「開く」の後に英字を送り、「内容:」の行に出た（`typed-compare.png`）。IME は通していない |

注: トレイのメニューは、シェルが送るのと同じ「右ボタンを離した」の知らせを、アイコンの持ち主の隠しウィンドウへ送って出した。Windows 11 では、新しいアイコンは「隠れているインジケーター」（^）の中に入るので、本当に右クリックする位置が定まらない。また、位置を誤ると他のアプリのメニューを押してしまう。そのため、メニューの組み立てと選んだ後の処理は確かめたが、アイコンの本当の右クリックは確かめていない。最後の節で、ユーザーに頼む。

証拠（git の外）は `.audit/tray-hotkey/run5/` と `.audit/tray-hotkey/run6-release/` にある。各案の記録（`*-app.log`）と、手順ごとの画面の画像を置いた。

確かめる途中で分かったことが 2 つある。

- 開発用の Electron 版 Jade（`C:\projects\Jade`）が動いていても、Ctrl+Shift+Space は登録できた。登録できない場合に備え、spike は Ctrl+Alt+Space に替えて記録する。本体では、登録できなかったことを設定画面で知らせる（Electron 版の `applyHotkey` が false を返すのと同じ）。
- Windows 11 では、新しいアイコンは ^ の中に入る。`Shell_NotifyIconGetRect` は ^ の位置を返した。

## 案ごとの良し悪し

| | 案 A: tray-icon 0.27 と global-hotkey 0.10 | 案 B: Win32 API を直接（windows 0.61） |
|---|---|---|
| 動いたか | 10 項目すべて OK | 10 項目すべて OK |
| コードの量（cargo fmt 後） | 110 行、unsafe は 0 か所 | 218 行、unsafe は 11 か所 |
| 新しい依存 | 9 個（tray-icon、muda、global-hotkey、keyboard-types、dpi、crossbeam-channel、windows-sys 0.59、windows-targets 0.52、windows_x86_64_msvc 0.52） | 0 個。windows 0.61 は GPUI が使っているので、feature を足すだけで済む |
| build の時間 | release で 9 個を合わせて約 21 秒（CPU の時間。うち muda が約 9 秒）。gpui クレート自身の build（約 28 秒）と並んで走るので、全体（143 秒）への上乗せはこれより小さい | 増えない |
| GPUI のループとの組み合わせ | クレートがメインスレッドに隠しウィンドウを作り、GPUI のループがそこへ配る。知らせは `set_event_handler` で受け、チャネルへ送る | 自分で隠しウィンドウを作る。ウィンドウプロシージャからチャネルへは、thread_local を経て送る |
| エクスプローラーの再起動 | クレートが "TaskbarCreated" を受けてアイコンを出し直す | 自分で受ける（spike では受けた。ただし確かめていない） |
| アイコン | `Icon::from_rgba` や、ファイルから作れる | exe に埋めたアイコンを `LoadImageW` で読む処理を、自分で書く（spike は既定のアイコンで代用した） |
| 呼び出しキーの設定の値 | `"CommandOrControl+Shift+Space".parse::<HotKey>()` でそのまま読める | Electron の書き方を読み解く処理を、自分で書く |
| メニュー | muda。チェック付きの項目や区切りも作れる | `AppendMenuW` で作る。見た目は案 A と同じ（`compare.png`） |

推す案は案 A である。案 B の利点は依存が増えないことだけだが、案 A の 9 個はどれも小さく、tauri が使う定番のクレートである。案 B では、エクスプローラーの再起動、アイコンの読み込み、キーの読み解きを自分で書いて保つことになる。

## 本体へ組み込むときの手順

S7 は `main.rs` と `app/mod.rs` を触る。S6 と同時には進めない。

1. `apps/jade-gpui/Cargo.toml` に `tray-icon = "0.27"`、`global-hotkey = "0.10"`、`raw-window-handle = "0.6"` を足す。`windows` は、GPUI と同じ 0.61 を `Win32_UI_WindowsAndMessaging` の feature で足す。
2. 新しいモジュール `resident.rs`（常駐）を作る。中身は `backend_crates.rs` の `start` とほぼ同じにする。持つものは `TrayIcon` と `GlobalHotKeyManager` で、アプリが動く間は落とさない。
   - アイコンは、exe に埋めたものと同じ画像を `Icon::from_rgba` で作る。
   - 呼び出しキーは、設定の `hotkey` を `parse::<HotKey>()` で読む。値が無ければ `CommandOrControl+Shift+Space` にする。空文字なら登録しない。登録できなければ、その旨を返す。
3. `Application::run` のコールバックの中で、`resident::start` を呼ぶ。GPUI のメインスレッドで作ることが要る。
4. 窓を開いたら、`on_window_should_close` で、設定の `closeAction` が `quit` でなければ隠して `false` を返す。HWND は `raw_window_handle` から取る。
5. チャネルを待つタスク（`cx.spawn`）で、`Open`、`Toggle`、`Quit` を処理する。`Toggle` は、窓が見えていて、かつ前面なら隠し、それ以外は `ShowWindow(SW_SHOW)` と `activate_window` で前に出す。`Quit` は、トレイを片付けてから終わる。
6. 設定画面の「ウィンドウ」のページに、「× で閉じたとき」（トレイに隠す、終了する）と「呼び出しのキー」を足す。キーを変えたら登録し直す。
7. 次は spike に無いので、本体で足す。
   - 初めてトレイに隠したときの知らせ（Electron 版の `hintTray`）。`tray-icon` には吹き出しの API が無いので、`Shell_NotifyIconW` の `NIF_INFO` を使うか、知らせ方を変える。
   - Windows のサインアウト・シャットダウンでは、隠さずに終わる（Electron 版の `query-session-end`）。
   - 終わるときに、窓の位置と大きさを覚える。
8. 確かめ方。`check.ps1` と同じ手順で、jade-gpui の release 版を確かめる。常駐中のメモリの使用量を測り、`docs/PERF.md` に足す。

元に戻すときは、S7 のコミットを revert する。設定に足した `closeAction` と `hotkey` は Electron 版と同じ名前なので、残っても害は無い。

## ユーザーに確かめてもらうこと

1. IME。`tray-hotkey.exe crates` を起動し、入力欄で日本語を変換する。× で隠し、Ctrl+Shift+Space で出し直した後も、変換と候補の窓の位置が正しいかを見る。トレイのメニューの「開く」で出し直した後も、同じように見る。
2. トレイのアイコンを本当に右クリックし、「開く」「終了」が効くかを見る。アイコンは ^ の中にある緑の四角である。左クリックで、窓が出たり隠れたりするかも見る。
3. 案 B（`tray-hotkey.exe win32`）でも、1 と 2 を同じように見る。案 B のアイコンは、Windows の既定のアプリのアイコンである。
