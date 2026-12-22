# jade-rs

Electron 版の Markdown メモアプリ Jade（`C:\projects\Jade`）を、Rust と GPUI に移したものです。目的は、Electron 版より劣る所が無く、それ以上に使えることです。文言と動きは Electron 版に合わせます。見た目の手本は、今の主なデスクトップアプリとブラウザに共通する作り（角丸、明暗だけの面、強調色はほぼ無し）です。前の見た目はタグ `design/before-stone` にあります。

## 守ること

- **報告の前に確かめる。** 「直した」「できた」と言う前に、自分で動かして確かめます。確かめていないことは、「確かめていない」と書きます。推測と実測を分けます。
- **不具合は、落ちるテストを先に書く。** 落ちることを確かめてから直し、同じテストが通ることを確かめます。落ちるテストを、直しより先にコミットします。テストにできない不具合（画面の見た目など）は、`verify` スキルで再現してから直し、同じ手順をもう一度通します。
- **レビューは、書いたセッションとは別のセッションがする。** 見る点は [REVIEW.md](REVIEW.md) にあります。別のセッションの報告も証拠ではないので、取り込む側が自分で動かして確かめます。
- **見落としは、仕組みにする。** 同じ見落としを次は機械が止めるように、テストか lint を 1 つ足します。足したチェックが、見落とした実例で落ちることを確かめます。
- 実 Vault（`%USERPROFILE%\Documents\Vault`）と、Electron 版の設定（`%APPDATA%\Jade`）には触りません。確かめは、一時フォルダのコピーで行います。
- プッシュ、main への取り込み、ブランチと作業ツリーの削除は、ユーザーが頼んだときだけ行います。

## 関門（テストを回す順番）

`tools\gate.ps1` が、段ごとにまとめて回します。速いものほど手前で毎回、遅いものほど後ろで区切りに回します。

| 関門 | タイミング | 回すもの | コマンド |
|---|---|---|---|
| ① | コミットの前 | フォーマット、取り込みのぶつかりの印、clippy（警告 0）、単体テストの全部（`%TEMP%` に物を残さないかも見る）、突き合わせの道具、道具のテスト（同じく） | `powershell -NoProfile -File tools\gate.ps1 -Stage commit` |
| ② | レビューに出す前 | ① と、release ビルド、SVG の描き方の突き合わせ（release で図ごとに 200 通り）、E2E テスト、CodeMirror 6 との突き合わせ（短い表。Electron 版が無い PC では飛ばす） | `powershell -NoProfile -File tools\gate.ps1 -Stage review` |
| ③ | レビュー | 別のセッションが、② の通ったコミットを見る | [REVIEW.md](REVIEW.md) |
| ④ | 取り込んだ後 | ② と、字の突き合わせ（Electron 版が出す文字が、jade-rs にも出ているか。`tools\parity-text`）。続けて Light・Dark を撮って目で見る | `powershell -NoProfile -File tools\gate.ps1 -Stage merge` |

- 書いている間は、触っている所のテストだけを回します（`cargo test -p jade-gpui <名前>`）。
- 同じ関門で 3 回落ちたら、止めてユーザーに知らせます。
- コミットの前のフック（`.githooks\pre-commit`）は、フォーマットと、取り込みのぶつかりの印（行の頭の `<<<<<<< `・`>>>>>>> `。`tools\conflict-markers.mjs`）を止めます。clippy と単体テストは、決まりとして守ります。フックで止めるのは、並列の直しが一区切りしてからにします（2026-11-28）。
- 単体テストと道具のテストは、`tools\temp-leak-check.mjs` を通して回します。専用の空の `%TEMP%` で回し、終わりに何か残っていれば、名前を出して落ちます（2026-12-06。`jade-core-save-*` が 9,000 個以上残っていた）。テストの一時フォルダーは、Drop で消える `tempfile::TempDir` にします。本物の `%TEMP%` の前後の数は比べません（並列の作業ツリーの物を拾うため）。
- 関門 ②・④ は、最後に「レビューの手がかり」（`tools\review-hints.mjs`。テストに足した待ち・飛ばしと、テストの変更が無いコミットの一覧）を出します。合否には入れません。レビュー役が 1 行ずつ見ます（[REVIEW.md](REVIEW.md)）。
- 編集欄の操作の突き合わせは `tools\cm-parity\` です。今わかっている差は `tools\cm-parity\known-quick.json` にあり、差が増えた・新しく出たときに落ちます。全部の表と無作為の並びは、夜に回す道具（`nightly.mjs`）で回します。差の一覧は `docs\cm-parity.md` です。
- E2E テストは `tools\e2e\run.ps1` です。ウィンドウを出さずに release 版を動かすので、画面の鍵を取らず、ユーザーが作業していても回せます。ケースは Electron 版の E2E を 1 件ずつ書き起こしたもので（`tools\e2e\cases`）、回し方・ケースの足し方は `tools\e2e\README.md`、仕組みを決めた理由は `docs\e2e-design.md` です。ケースの無い機能は、`verify` スキルでの画面の確認で代えます。

## 画面で確かめる

- `.claude\skills\verify\` の `drive.ps1` で、release 版を起動し、キーとクリックを送り、画像を撮ります。機能ごとの手順は `features\` にあります。
- 画面は 1 つしかありません。鍵は `drive.ps1` が取ります。ユーザーが操作している間は待ち、ウィンドウを前に出せなければキーを送りません。
- 見た目の崩れは、荒いデータで Light・Dark を撮って目で見ます（`tools\visual\stress.ps1`）。ふつうの画面は `tools\visual\run.ps1` です。どちらも Electron 版と並べて撮りますが、見た目の差は合否にしません。

## 書き方

- 使う部品: 確認の画面は `JadeApp::ask`（OS の確認の窓は使わない）、欄に収まらない文字は `crate::ellipsis`、スクロールバーは `crate::scrollbar`、動きは `motion.rs`、色と寸法は `theme`・`style`・`shape` の関数です。
- Electron 版の出典は、コメントに「style.css 304 行」の形で書きます（突き合わせの道具が数えます）。
- コメント、コミットメッセージ、文書は日本語で書きます。
- 劣る所の一覧は `docs\regressions.md`、機能ごとの状態は `docs\PARITY.md` です。
