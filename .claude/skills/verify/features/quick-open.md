# Ctrl+P でメモを探して開く

メモの名前の一部を打って、候補から開く。`@` で見出し、`#` でタグに切り替わる。

## Sub-features

- Ctrl+P で、上に入力欄と候補の一覧が出る
- 打った文字で候補が絞られる。お気に入りが先頭に出る
- Enter で、選んだメモが開く
- `@見出し` で、開いているメモの見出しへ移る
- `#タグ` で、そのタグのメモに絞る

## How to get to it (user POV)

どの画面からでも Ctrl+P を押す。

## Driving it with drive

```powershell
drive launch
drive keys "^p"
drive text "手順書"
drive shot quick-typed
drive keys "{ENTER}"
drive shot quick-opened
```

合格の条件は次の 2 つ。

1. `quick-typed.png` の候補の一番上が「手順書」である。
2. `quick-opened.png` で、タブと大きな題が「手順書」である。

## Gotchas

- 「手順書」は `%USERPROFILE%\Documents\Vault` にあるメモ。別の Vault を開いたときは、その Vault にあるメモ名に変える。
- まだ一度も通していない。最初に通した日を README の表に書く。
