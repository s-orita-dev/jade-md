# README のスクリーンショット

ルートの [README.md](../../README.md) に載せる画像と、その撮り方です。

| ファイル | 中身 |
|---|---|
| `memo-light.png` | 明るいテーマ（Stone Light）。コールアウト・チェックリスト・コードブロック・表 |
| `diagram-dark.png` | 暗いテーマ（Stone Dark）。Mermaid の図・数式・情報パネル |
| `vault/` | 撮るときに開く、サンプルの Vault。中身は作った例です。ホームページの画像と体験版も、これを使います |

## 撮り直す

前提は、release 版（`cargo build --release -p jade-gpui`）があることです。窓を出さずに動かすので、画面にもキーボードにも触りません。リポジトリのルートで実行します。

```powershell
node site/shots-src/take.mjs readme
```

2 枚が置き換わります。画像は 1600×1000 です（窓 1280×800、拡大率 125%）。元に戻すときは `git restore docs/screenshots` を使います。
