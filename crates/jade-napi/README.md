# jade-napi

`jade-core` を Node / Electron から呼ぶための N-API モジュールです。Electron 版の Jade への組み込みは、していません。

```powershell
cd crates\jade-napi
npm run build   # release でビルドし、jade_napi.node をこのフォルダに置く
npm test        # ビルドして Node のテスト（Electron 版の textfile.js・parseFile との比較を含む）
npm run bench   # Electron 版の読み込み・検索との速さの比較（target\bench-vault-v2-20000 を作る）
```

- API は [index.d.ts](index.d.ts) にあります。メモの形は Electron 版と同じです（`meta['#raw']` に frontmatter の元の文字）。
- `scanRoot` はスレッドプールで動き、Promise を返します。文字の位置（バックリンクの行）は UTF-16 の位置で返します。
- N-API なので、同じ `.node` を Node 24 と Electron 44（N-API 10）の両方で読めます（2026-11-26 に確かめました）。
- Electron 版の場所は環境変数 `JADE_DIR` で変えられます（既定は jade-rs の隣の `Jade`）。無ければ比較のテストは飛ばします。

## 速さ

2 万件、ファイルが OS のキャッシュに載った状態、5 回の中央値です（2026-11-26）。

| 処理 | Electron 版（JS） | jade-napi |
|---|---|---|
| 読み込み（走査・解析） | 598ms | 311ms |
| 検索の前準備 | 54ms（1 回目の検索で小文字化） | 164ms（`new Vault`。受け渡しを含む） |
| 検索（ほぼ全件に一致する 3 語） | 3.3ms | 2.4ms |
| 検索（18 件に一致する語） | 10.5ms | 0.3ms |
| タグの集計 / バックリンク 1 件 | （未計測） | 2.4ms / 0.01ms |

- 作った直後のファイルを初めて読むときは、JS・Rust とも 3〜6 秒かかりました（ウイルス対策ソフトの検査と思われます）。起動時の読み込みの遅さは、この I/O が大半を占めるため、jade-napi に替えても大きくは縮まりません。
- Electron 版は 2 回目以降の起動で読み込みのキャッシュを使うので、実際の差はさらに小さくなります。
