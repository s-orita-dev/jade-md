# Jade

[English](README.md) | 日本語

ローカルの Markdown ファイルをそのまま使う、Windows 向けのナレッジメモです。Rust と [GPUI](https://www.gpui.rs/) で書いています。

![メモの画面。左に一覧・ステータス・タグ、右にコールアウト・チェックリスト・コードブロック・表のあるメモ](docs/screenshots/memo-light.png)

![暗いテーマ。Mermaid の図と数式のあるメモと、右に情報パネル（アウトライン・バックリンク・タグ）](docs/screenshots/diagram-dark.png)

## 特長

- **1 ファイル 1 メモ** — 開いたフォルダの `.md` をそのままメモとして扱います。独自のデータベースは持たないので、Git・VS Code・同期ツールからも普通のファイルとして使えます。
- **書いたそばから Markdown の見た目に** — 見出し・表・コードブロック・数式・Mermaid の図などを、編集しながら表示します（ライブプレビュー）。
- **探す・つなぐ** — 全文検索（`tag:`・`title:`・`code:`・`status:`・正規表現）、`[[メモへのリンク]]`、バックリンク、タグ、ステータス。
- **エンジニア向けの道具** — 表の入力支援、変数付きコピー（`{{host}}` など）、パスワードなどの伏せ字、複数カーソル、分割表示。
- **すぐ呼び出せる** — トレイに常駐し、`Ctrl+Shift+Space` でほかのアプリの上から呼び出せます。`Ctrl+Shift+N` の書き留め窓で、思いついたことをその場でメモにできます。
- **出力** — HTML・PDF への出力と印刷ができます。画像・Mermaid の図・数式も含まれます。
- **軽さ優先** — 大きいフォルダでも、一覧の表示と検索が軽く動くように作っています。2 万件のフォルダで測った記録は [docs/PERF.md](docs/PERF.md) にあります。

## インストールする

[Releases のページ](https://github.com/s-orita-dev/jade-md/releases)から、次のどちらかを取ります。

- `Jade-Setup-<版>.exe`: インストーラーです。実行すると、スタートメニューとデスクトップに Jade が入ります。
- `Jade-<版>-win.zip`: 展開して、中の `Jade.exe` を起動します。

どちらも署名していません。初めて実行するとき、Windows が「Windows によって PC が保護されました」と出すことがあります。署名の準備と方針は [Code signing policy](CODE_SIGNING_POLICY.md) にあります。

## 使い方

1. 最初の画面の「**フォルダを開く**」で、メモを置くフォルダ（例: `D:\Vault`）を開きます。2 つ目からは、サイドバーの空いている所を右クリック →「**フォルダを開く…**」で開きます。
2. `Ctrl+N` で書いて、`Ctrl+S` で保存します。

機能の詳しい説明は、アプリの **ヘルプ（`F1`）** にあります。中身は [apps/jade-gpui/assets/help.md](apps/jade-gpui/assets/help.md) です。

## 動作環境

- Windows 11。確かめているのは Windows 11 だけです。
- Mermaid の図・数式・PDF への出力・印刷は、WebView2 ランタイムを使います。Windows 11 には入っています。
- macOS と Linux では動きません。

## ビルドする

ソースからビルドする手順です。

必要なものは次のとおりです。

- Rust（MSVC 版の stable。確かめている版は 1.100.0）
- Visual Studio Build Tools（「C++ によるデスクトップ開発」と Windows SDK）
- Node.js（テストの道具を回すときだけ。確かめている版は 24）

```powershell
cargo run --release -p jade-gpui               # 起動する
cargo run --release -p jade-gpui -- D:\Vault   # フォルダを指定して起動する（指定したフォルダは覚えません）
cargo build --release -p jade-gpui             # target\release\jade-gpui.exe を作る
```

メモのフォルダには、アプリのデータを置きません。設定などの保存先は、ヘルプの「アプリのデータの保存先」にあります。

## テストする

テストは `tools\gate.ps1` が、段ごとにまとめて回します。

```powershell
git config core.hooksPath .githooks                           # コミットの前のフックを有効にする（最初に 1 回）
powershell -NoProfile -File tools\gate.ps1 -Stage commit      # フォーマット、clippy、単体テスト、道具のテスト
powershell -NoProfile -File tools\gate.ps1 -Stage review      # 上に加えて、release ビルド、E2E テストなど
```

- E2E テストは、ウィンドウを出さずに release 版を動かします。回し方は [tools/e2e/README.md](tools/e2e/README.md) にあります。
- Electron 版との突き合わせは、Electron 版のリポジトリが無い PC では飛ばします。

## 構成

```
apps/jade-gpui/         アプリ本体
crates/jade-core/       Vault の読み込み・タグ・リンク・検索・保存（UI に依存しないライブラリ）
crates/jade-linebreak/  日本語の折り返しの禁則
crates/jade-napi/       jade-core を Node / Electron から呼ぶ N-API モジュール
vendor/gpui/            GPUI 0.2.2 の写し（変えた所は vendor/gpui/JADE.md）
vendor/resvg/           resvg 0.45.1 の写し（変えた所は vendor/resvg/JADE.md）
tools/                  関門、E2E テスト、Electron 版との突き合わせの道具
docs/                   機能の対応表、劣る所の一覧、速さの記録、設計の記録
spikes/                 作る前の検証
```

ライブラリの説明は、[crates/jade-core/README.md](crates/jade-core/README.md) と [crates/jade-napi/README.md](crates/jade-napi/README.md) にあります。

## Electron 版との関係

Jade は、はじめ Electron で作りました（1.x）。このリポジトリ（jade-rs）は、それを Rust と GPUI に移したものです。Electron 版にある機能はすべて移す方針で、見た目と文言も Electron 版に合わせています。

| 文書 | 中身 |
|---|---|
| [docs/PARITY.md](docs/PARITY.md) | 機能ごとの状態（済・一部） |
| [docs/regressions.md](docs/regressions.md) | Electron 版より劣る所の一覧 |
| [docs/cm-parity.md](docs/cm-parity.md) | 編集欄の操作の、CodeMirror 6 との差 |
| [docs/PERF.md](docs/PERF.md) | 速さとメモリの記録 |

## ライセンス

[MIT License](LICENSE) です。

次のものは、それぞれのライセンスで同梱しています。

| 同梱物 | ライセンス |
|---|---|
| `vendor/gpui`（GPUI 0.2.2） | Apache-2.0（[LICENSE-APACHE](vendor/gpui/LICENSE-APACHE)） |
| `vendor/resvg`（resvg 0.45.1） | Apache-2.0 OR MIT（[LICENSE-APACHE](vendor/resvg/LICENSE-APACHE)・[LICENSE-MIT](vendor/resvg/LICENSE-MIT)） |
| Mermaid 11.17.2 | MIT（[LICENSE-mermaid](apps/jade-gpui/assets/webview/LICENSE-mermaid)） |
| KaTeX 0.16.47 | MIT（[LICENSE-katex](apps/jade-gpui/assets/webview/LICENSE-katex)）。フォントは SIL OFL 1.1 |
| アイコン（`apps/jade-gpui/assets/icons`）。一部は [Tabler Icons](https://tabler.io/icons) を元にしています | MIT（[LICENSE-tabler-icons](apps/jade-gpui/assets/LICENSE-tabler-icons)） |

依存するクレートは [Cargo.lock](Cargo.lock) にあります。Mermaid と KaTeX が束ねている npm の部品は [NOTICE-bundled.txt](apps/jade-gpui/assets/webview/NOTICE-bundled.txt) にあります。

インストーラーと zip には、Jade 自身のライセンス（`LICENSE.txt`）と、`Jade.exe` に入っている部品のライセンスの一覧（`THIRD-PARTY-LICENSES.txt`）を入れています。同じ一覧は、次のコマンドで作れます。

```powershell
node tools\third-party-licenses.mjs write target\THIRD-PARTY-LICENSES.txt
```
