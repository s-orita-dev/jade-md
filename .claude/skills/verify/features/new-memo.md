# 新規メモを作って保存する

Ctrl+N で空のメモを開き、書いて Ctrl+S で保存する。本文の 1 行目がファイル名になる。

## Sub-features

- Ctrl+N で、空のメモのタブが開く
- 本文の 1 行目が、タイトルとファイル名になる
- Ctrl+S で、開いているフォルダの直下に `<1 行目>.md` を書く
- 画面下の帯に「保存しました 時:分（Vault/<名前>.md）」が出る
- 一覧のメモの数が 1 増える

## How to get to it (user POV)

どの画面からでも Ctrl+N を押す。カーソルは本文の 1 行目に入る。

## Driving it with drive

```powershell
drive launch
drive keys "^n"
drive text "検証メモ"
drive keys "{ENTER}"
drive text "日本語で一行書いた。"
drive shot typed
drive keys "^s"
drive shot saved
```

合格の条件は次の 3 つ。

1. `saved.png` で、タブと大きな題が「検証メモ」で、画面下に「保存しました」が出ている。
2. 一覧の件数が、`start` の画像より 1 多い。
3. Vault のコピーの `検証メモ.md` の中身が、`検証メモ` と `日本語で一行書いた。` の 2 行である。

```powershell
Get-Content "$env:TEMP\jade-verify\Vault\検証メモ.md" -Encoding UTF8
```

## Gotchas

- 日本語は `drive text` で直接入れている。IME の変換を通した入力は、この手順では確かめていない。
- 同じ名前のメモがあると、名前が変わる。Vault のコピーに `検証メモ.md` が無いことを先に確かめる。
