# Code signing policy（コード署名の方針）

Jade releases are not code-signed at this time.

現在、配っている版には署名していません。署名の方法は決まっていません。決まったら、証明書の発行元をこのページに書きます。署名した版は、[Releases のページ](https://github.com/s-orita-dev/jade-md/releases)の説明に、署名したことを書きます。

## 署名する物（署名を始めた後）

- [Releases のページ](https://github.com/s-orita-dev/jade-md/releases)に置く `Jade-Setup-<版>.exe`（インストーラー）と `Jade-<版>-win.zip` の中の `Jade.exe`。
- 署名するのは、このリポジトリのソースから GitHub Actions（[.github/workflows/release.yml](.github/workflows/release.yml)）でビルドした物だけです。手元でビルドした物には署名しません。

## 役割

| 役割 | 担う人 |
|---|---|
| Committers and reviewers（コミットとレビュー） | [s-orita-dev](https://github.com/s-orita-dev) |
| Approvers（署名の承認） | [s-orita-dev](https://github.com/s-orita-dev) |

- ほかの人からの変更（プルリクエスト）は、取り込む前に上の人が中身を確かめます。
- 署名を始めた後は、リリースのたびに上の人が手で承認します。
- 上の人は、GitHub で多要素認証を使います。

## Privacy policy（プライバシー）

This program will not transfer any information to other networked systems unless specifically requested by the user or the person installing or operating it.

Jade は、利用者が指定しない限り、ネットワークの先へ情報を送りません。

- 更新の確認は、設定の「更新の確認先」に利用者が指定したフォルダだけを読みます。既定は空で、そのときは確認しません。
- メモの中のネットの画像（`https://` など）は表示しません。
- リンクは、利用者が開いたときだけ、既定のブラウザーで開きます。
- Mermaid の図・数式・PDF への出力・印刷には、Windows の WebView2 ランタイム（Microsoft）を使います。WebView2 ランタイムの扱いは、[Microsoft のプライバシーに関する声明](https://privacy.microsoft.com/privacystatement)に従います。
