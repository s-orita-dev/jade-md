# jade-core

Jade の Vault（Markdown のフォルダ）を読み、タグ・`[[リンク]]`・バックリンク・検索・保存を扱うライブラリです。UI には依存しません。

## 実際のフォルダで確かめる

```powershell
# 件数と所要時間を出す（メモの中身は出さない）
cargo run --release -p jade-core --example vault_stats -- D:\Vault "tag:todo"

# Electron 版の読み込みキャッシュ（%APPDATA%\Jade\cache）と、読み込み結果が一致するかを確かめる
cargo run --release -p jade-core --example cache_parity -- D:\Vault
```

`cache_parity` は、Electron 版が最後に読んだ後で変わったメモは比べません（件数を出します）。食い違いがあれば、終了コード 1 で終わります。Electron 版のファイルは読むだけです。

## Electron 版との違い

Electron 版の仕様（`renderer/help.md` と各モジュール）に合わせています。意図して変えた点は次のとおりです。

| 項目 | Electron 版 | jade-core | 理由 |
|---|---|---|---|
| コードの中の除外（タグ） | `maskCode` がコードブロックの 1 行目しか除外せず、閉じの次の行を除外する | 開きから閉じまでを除外 | Electron 版の不具合（Node で確認済み） |
| コードの中の `[[リンク]]` | バックリンクに数える | 数えない | 編集画面の表示（コードの中はリンクにしない）とそろえる |
| `[[a/b]]` の解決 | 文字列の末尾一致（フォルダ `xa` の `b` にも一致） | フォルダの区切りで一致 | 意図しないメモに解決しないように |
| 読めないフォルダ・ファイル | 黙って飛ばす | `ScanResult::errors` に理由を残す | 例外を握りつぶさない |
| 検索の正規表現 | JavaScript の正規表現 | Rust の `regex`（先読み・後読み・後方参照なし） | エラーとして知らせる |
| 一覧・バックリンクの並び | 日本語の読み順（`Intl.Collator`） | 文字コード順 | 並べ方は UI 側で決める |
