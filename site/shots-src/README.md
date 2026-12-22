# ホームページの画面の絵（Rust 版から撮る）

ホームページ（`site/src`）に載せるアプリの画面は、すべて Rust 版 Jade（`target\release\jade-gpui.exe`）から撮ります。Electron 版の画面は載せません。

ページは見る人の明暗に合わせるので、どの絵も Dark（`<名前>.png`）と Light（`<名前>-light.png`）の 2 枚を撮ります。`hero` は Dark だけです。

## 撮り方

前提は、`target\release\jade-gpui.exe` ができていることです（この道具は、ビルドしません）。窓を出さずに動かす E2E の仕組み（`tools/e2e`）を使うので、画面にもキーボードにも触りません。リポジトリのルートで実行します。1 分ほどかかります。

```powershell
node site/shots-src/take.mjs
```

名前を選んで撮るときは、カンマで並べます。

```powershell
node site/shots-src/take.mjs fig,cmd
```

英語のページ（`/en/`）の絵は、`--en` を付けて撮る。英語の画面で `docs/screenshots/vault-en` を開き、`site\public\shots\en\` に書く。

```powershell
node site/shots-src/take.mjs --en
```

期待される結果: 絵ごとに「`<名前>: <幅>×<高さ>（窓 <幅>×<高さ>）`」が出て、`site\public\shots\<名前>.png` が置き換わる。元に戻すときは `git restore site/public/shots` を使う。

撮り直したら、切り抜き（`site/src/pages/index.astro` の `DIAGRAM`・`FLOW_PHONE`・`MATH_PHONE`・`VARS`・`VARS_PHONE` と、`site/src/data/figure.tsx` の `PHONE_RECT`）が、絵の中の同じ所を指しているかを、絵を開いて確かめる。位置は、撮った窓の CSS の px（画像の px ÷ 1.25）。

## 絵と設定

開くメモは、サンプルの Vault（`docs/screenshots/vault`）。窓の大きさなどの設定は `ui-<名前>.json`、開いた後の 1 手は `take.mjs` の `SHOTS` にある。

| 名前 | 窓（CSS の px） | 開く物 | ページでの使い所 |
|---|---|---|---|
| `fig` | 1128×888 | DB のバックアップ手順 | 体験版。動く画面を出さない画面と、出すまでの間 |
| `fig-diagram` | 1128×888 | 同じ。一覧の「デプロイの流れ」を押す | 「図のあるメモを開く」の後と、「図と数式も、メモの中に」の絵 |
| `fig-tag` | 1128×888 | 同じ。「タグ」を開いて「infra」を押す | 「タグで絞り込む」の後 |
| `fig-vars` | 1128×888 | 同じ。コードブロックのコピーを押す | 「変数を入れてコピー」の後 |
| `vars-filled` | 1128×888 | `fig-vars` と同じ。変数に前の値がある（`varValues`） | 「値を入れてからコピー」の絵 |
| `phone-fig` | 784×960 | DB のバックアップ手順。サイドバーは 340px | 幅 800px 以下の体験版の絵（本文の欄だけを切り抜く） |
| `hero` | 940×564 | DB のバックアップ手順 | OG 画像（検索エンジン・SNS 向け） |
| `cmd-0`〜`cmd-3` | 760×480 | `cmd/作業メモ.md`。1 行目だけのファイルから始めて、外から 1 行ずつ足し、Jade に読み直させる | 「コマンドプロンプトと Jade」の右の窓。左の字も同じファイルを読む（`site/src/data/cmd.ts`） |

- `fig`・`fig-*`・`vars-filled` の窓 1128×888 は、体験版の大きさ（`site/src/data/shots.ts` の `FIG_W`・`FIG_H`）。絵と動く画面で、部品の場所がずれない。
- `fig-*` の押す物は、動く画面の同じ操作（`site/demo/control.js` の `jadeDemo.run`）と合わせてある。
