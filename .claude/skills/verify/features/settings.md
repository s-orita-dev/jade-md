# 設定を変えて覚えさせる

Ctrl+, で設定画面を開き、項目を変える。変えるとすぐ効き、`ui-state.json` の `prefs` に書く。

## Sub-features

- Ctrl+, か、コマンドパレットの「設定」で開く
- 左にページ（外観・本文・メモとタブ・一覧・情報）、右に項目
- 変えるとすぐ画面に効く
- 変えた値は、`%APPDATA%\jade-gpui\ui-state.json` の `prefs` に書く

## How to get to it (user POV)

Ctrl+, を押す。

## Driving it with drive

```powershell
drive launch
drive keys "^,"
drive shot settings-open
```

`settings-open.png` で「本文」のページの位置を確かめ、`drive click -X <x> -Y <y>` で開く。
「行番号を表示する」を押し、`drive shot settings-changed` を撮る。

2026-11-27 に、幅 1618・高さ 1047 のウィンドウで通した。そのときの位置は、「本文」のページが (339, 219)、「行番号を表示する」が (737, 571)、「書式ツールバーを表示する」が (737, 695) だった。

合格の条件は次の 2 つ。

1. `settings-changed.png` で、本文の左に行番号が出ている。
2. launch の APPDATA の `jade-gpui\ui-state.json` の `prefs` に、行番号の項目が入っている。

```powershell
Get-Content "$env:TEMP\jade-verify\AppData\jade-gpui\ui-state.json" -Encoding UTF8
```

## Gotchas

- クリックの位置は画面の大きさで変わる。毎回、直前の画像から決める。
- 設定画面を開いている間、後ろの本文の欄は灰色で中身が見えない。閉じると戻る。
