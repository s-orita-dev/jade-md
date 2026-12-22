# site/（Jade のホームページ）

- `site/` の下のページを作る・直す前に、[DESIGN.md](DESIGN.md) を読みます。すべてのページは、その決まり（2 章）と禁止（3 章）に従います。
- 「できた」と言う前に、DESIGN.md の 6 章の確かめ方を通します。
- 本物のページは `src/`（Astro）です。`node site/build.mjs` で `dist/` に書き出します。ページに出すアプリの絵は、すべて配っている Jade（Rust 版）から撮ります（`shots-src/`）。動く画面（`demo/`）は、Rust 版の見た目に合わせた物だけを出します。
- 下絵（`design/` の `a.html`・`b.html`・`c.html`）は、案を選ぶために作った物で、中のアプリの画面は Electron 版です。本番には使いません。前のページ（`index.html`・`pages.mjs`・`serve.mjs`）は、下絵と比べるために残してあります。
- 公開（`wrangler pages deploy`）は、ユーザーの確認を取ってから行います。公開したら、すぐに `node site/live-check.mjs` を動かし、本番の全部のファイルが同じになってから、ページを開きます（行き渡る前に開くと、違う中身がキャッシュに残ります）。
