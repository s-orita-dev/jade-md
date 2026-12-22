# 用語の対訳と英語の書き方（i18n）

画面の文を英語にするときの、言葉の対訳と書き方の決まりです。仕組みと手順は [i18n.md](i18n.md) にあります。
アプリの文・F1 のヘルプ・AI ガイド・ホームページ・README は、ここの言葉にそろえます。新しい言葉を訳したら、ここに足します。

方針: 直訳にしない。英語の人がメモアプリ（Obsidian・Notion・Bear）と Windows 11・VS Code で見慣れた言葉を選ぶ。

## 中心の言葉

| 日本語 | 英語 | 決めた理由・使い方 |
|---|---|---|
| メモ | note | Obsidian・Bear・Apple Notes と同じ。「memo」は使わない（英語では社内の通達の意味が強い） |
| 新規メモ | New note | |
| 無題 | Untitled | 新しいメモの既定の名前の訳は、ファイル名に残るので別に決める（末尾の「文のほか」を見る） |
| Vault | vault | 文の中では小文字。Obsidian と同じ言葉 |
| フォルダ | folder | |
| ルート（サイドバーに足したフォルダ） | root folder | |
| 一覧（サイドバーのメモの並び） | list / note list | 設定のページ名は「List」 |
| ツリー | tree | |
| サイドバー | sidebar | 1 語 |
| 情報パネル | info panel | |
| タブ | tab | |
| ペイン | pane | VS Code の editor group ではなく pane（Obsidian と同じ） |
| 分割・右に分割 | split / Split right | |
| 分割を閉じる | Close split | |
| ピン留め | pin / Pin tab | 外すのは Unpin tab |
| 仮開き（プレビューのタブ） | preview tab / Open as preview | VS Code の preview mode と同じ考え |
| お気に入り | favorites / Add to favorites・Remove from favorites | |
| タグ | tag | |
| ステータス | status | |
| 進行中・保留・完了・中止 | Active・On hold・Done・Dropped | 値は英語の識別子（active など）と同じ並び |
| なし（ステータス無し） | None | |
| テンプレート | template | |
| テンプレートフォルダ | template folder | |
| コマンドパレット | command palette | 文の中では小文字。Obsidian・VS Code と同じ |
| 設定 | Settings | 画面の名前なので頭を大文字 |
| 見出し | heading | |
| 本文 | body / editor | 設定のページ名は「Editor」。文の中では the note body |
| タイトル | title | |
| コールアウト | callout | Obsidian と同じ |
| コードブロック | code block | |
| 表 | table | |
| 図（Mermaid など） | diagram | |
| 式（数式） | math / equation | ブロックは math block |
| リンク・バックリンク | link・backlink | |
| 閲覧専用 | read-only | 切り替えは Make read-only・Make editable |
| 共有モード | presentation mode | 画面共有で見せるための形。「share」はファイルの共有と取り違えるので使わない |
| 伏せ字 | masked text / mask | パスワードなどを ●●● にする所 |
| 書き留め窓 | quick capture window | |
| 常駐・トレイ | runs in the background・tray / system tray | Windows 11 の英語の画面は「system tray」 |
| 呼び出しのキー | global shortcut / Show Jade shortcut | |
| 履歴 | version history | 1 つの版は version |
| 出力（HTML・PDF・印刷） | export / Export as HTML | |
| 取り込む | import | |
| ごみ箱 | Recycle Bin | Windows の名前。頭を大文字 |
| 削除 | Delete | ごみ箱へ移す動きも Delete（Windows と同じ） |
| 名前を変更 | Rename | |
| エクスプローラーで表示 | Show in File Explorer | Windows 11 の言い方 |
| パスをコピー | Copy path | |
| 保存・未保存 | save・unsaved | |
| 自動保存 | auto save | VS Code の Auto Save と同じ 2 語 |
| 下書き | draft | |
| 更新（新しい版） | update | |
| 読み直す | reload | |
| テーマ | theme | |
| 形（窓枠・ブロック） | shape (Frame・Block) | 設定の「形」は Shape、値は Frame・Block |
| 強調の色 | accent color | Windows 11 と同じ言葉 |
| 書式ツールバー | formatting toolbar | |
| 状態の帯 | status bar | |
| 行番号 | line numbers | |
| 折り返し | word wrap | VS Code と同じ |
| ようこそ画面 | Welcome page | |
| 外観・本文・メモとタブ・一覧・ウィンドウ・情報 | Appearance・Editor・Notes & tabs・List・Window・About | 設定のページ名 |
| 言語 | Language | 設定の項目名は日本語の画面でも「言語 / Language」と書く。値は「日本語」「English」と、その言語自身で書く |
| 共有範囲（共有モードで見せるフォルダ） | presentation scope | 「shared folder」は更新の置き場所（共有フォルダ）に使うので分ける |
| 共有フォルダ（更新の置き場所） | shared folder | |
| 既定のアプリ | default app | Windows 11 の言い方 |
| 書式ガイド（AGENTS.md） | format guide | |
| 角印（帳面の形のステータスの 1 字） | A・H・D・X | 進・留・済・止。四角に 1 字で収めるため、英語の頭文字（Dropped は Done と重なるので X） |
| 閲覧専用の印（タブの名前の後ろ） | (read-only)・(unsaved)・(preview tab: …) | |
| 取り込みの「手元」「取込」 | Existing・Incoming | 差分の見出し |
| 取り込みの種類・すること（新規・差分あり・同一 / 追加・上書き・別名で追加・取り込まない） | New・Different・Same / Add・Overwrite・Add as a copy・Skip | 取り込みの一覧の札と選ぶ欄 |
| 帳面の状態の帯の 1 字（閲・編） | R・E | 閲覧専用・編集中。角印と同じく頭文字 |
| コールアウトの種類（メモ・ヒント・重要・注意・警告） | Note・Tip・Important・Warning・Danger | 書き方の名前（NOTE・TIP・IMPORTANT・WARNING・DANGER）と同じ語 |
| 終了（メニューの項目） | Exit | タイトルバーとトレイのメニュー。設定の値の「終了する」は Quit |
| 並び順（名前順・更新日時（新しい順）） | Name・Date modified (newest first) | エクスプローラーの言い方 |
| お知らせの枠の見出し（お知らせ・エラー） | Notice・Error | 下に出る知らせの枠の左上の小さな字 |
| 書式ガイド（AGENTS.md） | format guide | フォルダの右クリック・パレット・知らせで同じ名前にする（formatting guide とは書かない） |
| 段落の形式・挿入 | Paragraph style・Insert | 書式ツールバーと本文の右クリックの下の段 |
| 見出し1・本文（記号を外す） | Heading 1・Normal text (remove markup) | |
| 箇条書き・番号付きリスト・チェックリスト・引用・区切り線 | Bulleted list・Numbered list・Checklist・Quote・Horizontal rule | |
| 太字・斜体・太字＋斜体・取り消し線・装飾を解除 | Bold・Italic・Bold italic・Strikethrough・Clear formatting | |
| 名前とキーの間（メニューの「見出し1　Ctrl+Alt+1」） | 半角の空白 2 つ（Heading 1  Ctrl+Alt+1） | 全角の空白は英語の文に残さない |
| 置換・すべて置換・大文字・小文字を区別・正規表現 | Replace・Replace all・Match case・Regex | 正規表現はどこでも regex（検索欄の件数の所に「Invalid regex」が入る幅しか無いため、短い方に揃える） |
| 列の寄せ方（左寄せ・中央・右寄せ・指定なし） | Column alignment (left・center・right・default) | メニューの項目は Left・Center・Right・Default |
| 昇順（小さい順・あ→ん）・降順 | Ascending (A→Z)・Descending (Z→A) | |
| 変数（{{名前}}） | variable（{{Name}}） | 入れる字も英語の名前にする |
| 脚注 | footnote | |
| 拡大表示の「全体」 | Fit | 「全体を表示」は Fit to window |
| リンク | Link | 書式の「リンク（Ctrl+K）」・/ の一覧・配色の名前（見出し・太字と並ぶ要素の名前）に合わせて単数にした。情報パネルの見出しも同じ鍵なので Link になる（複数形にするには、文脈で鍵を分ける仕組みが要る） |
| 入力候補 | Suggestions | / の一覧・語の候補の窓の、枠の上の名前 |
| 日付（11月3日・2025年11月3日・ホームの見出し） | Dec 3・Dec 3, 2025・December 12 | 月は名前で書く（一覧は短い形、ホームの見出しは長い形）。曜日は Saturday |
| たった今・5 分前・昨日 | Just now・5 minutes ago・Yesterday | |
| 文字数・行数（状態の帯） | 25 characters・4 lines・12 selected | |

## 書き方の決まり

| 決まり | 例 | 出典・理由 |
|---|---|---|
| 頭だけ大文字（sentence case）。固有名詞は別 | Open command palette・Show in File Explorer | Microsoft の書き方の手引き（Capitalization）。Obsidian も同じ。VS Code の Title Case には合わせない |
| ボタン・メニューは動詞で始める | Delete note・Copy path | Windows 11・Obsidian |
| ボタン・メニュー・項目名・見出しに句点（.）を付けない | Save | |
| 説明の文（ヒント・確認の文・お知らせ）は句点で終える。1 文でも付ける | This note was changed by another app. | |
| 続けて画面を開く・選ぶ項目は、終わりを `…`（1 字の省略記号）にする | Rename… | 日本語の文が「…」で終わる所は、英語も「…」で終える。`...`（3 つの点）は使わない |
| キーは `Ctrl+Shift+P` の形（+ の前後に空白を置かない。キーの名前は頭を大文字） | Ctrl+Alt+M・F1・Esc・Enter | Microsoft の Keys and keyboard shortcuts |
| 数と単位の間は空白を 1 つ。px・% は付ける | 14 px・1.5 seconds・200% | 単位を語で書く（seconds）。px は Windows の設定と同じく空白を置く |
| 数で形の変わる文は、表で `{n\|1 のとき\|ほか}` を使う | 1 note・3 notes | 仕組みは i18n.md |
| 日本語の「」で囲んだ名前は、英語では “ ”（曲がった引用符）で囲む。「」・（）など全角の記号は残さない | Delete “Meeting notes”? | 全角の記号は英語の表で止まる（tools/i18n-check.mjs） |
| 日本語の括弧の補足（〜（…））は、英語ではかっこを減らし、文を分けるか、– で続ける | | 長くなりすぎるのを防ぐ |
| 「〜してください」は命令の形にし、please を付けない | Enter a name. | Microsoft の手引き（please を使わない） |
| 敬体の「〜します」の説明は、主語を省いた現在形 | Shows the note’s location at the bottom of the sidebar. | |

## 調べた出典

- Microsoft Writing Style Guide「Capitalization」: https://learn.microsoft.com/en-us/style-guide/capitalization （UI の名前・ボタンは sentence case）
- Microsoft Writing Style Guide「Keys and keyboard shortcuts」: https://learn.microsoft.com/en-us/style-guide/a-z-word-list-term-collections/term-collections/keys-keyboard-shortcuts （+ の前後に空白を置かない・keyboard shortcut の言い方）
- Microsoft Writing Style Guide「Formatting text in instructions」: https://learn.microsoft.com/en-us/style-guide/procedures-instructions/formatting-text-in-instructions （名前の終わりの … の扱い）
- Obsidian Help「Tabs」: https://obsidian.md/help/tabs （tab・pin・split の言い方）
- VS Code・Windows 11 のメニューの言い方（Split right・Close others・Copy path・Show in File Explorer・Recycle Bin・Auto Save・word wrap）は、それぞれの英語の画面の言葉に合わせた（ページは開いて確かめていない。訳した文の見直しで確かめる）

## 文のほかに、言語で変わる物（後の割り振り用）

この一段では手を付けていない物です。手間は、訳す文の数と、仕組みを足すかで見積もった目安です。

| 物 | どこにあるか | 英語でどうするのが自然か | 手間 |
|---|---|---|---|
| 日時の書き方 | `apps/jade-gpui/src/clock.rs`・履歴の一覧（`app/history.rs`）・情報パネル（`doc_stats.rs`）・「〜分前」など | 日付は ISO（2026-01-15）のままでよい。相対の言い方（3 分前）は tf! と数の形（`3 minutes ago`） | 小〜中（文を tf! にする。決まった形なので仕組みは要らない） |
| 数の書き方 | 文字数・件数（`doc_stats.rs`・検索の件数） | 3 桁ごとのカンマ（12,345）。日本語も同じなら変えない | 小 |
| 並べ替え | `crates/jade-core/src/collate.rs`（ICU の ja の照合） | 英語の人のメモは英字が多い。ja の照合でも英字は A→Z に並ぶので、そのままでよい。英語の画面で `und` の照合に替える案は、並びが言語で変わる不思議さの方が大きい | 小（替えない判断を残す） |
| 新しいメモの名前（「無題」）・日付の初期タイトル | `crates/jade-core/src/save.rs` の「無題」・`prefs.rs` の newMemoTitle | 英語の画面では「Untitled」。ファイル名に残るので、言語を替えても前のメモの名前は替えない | 小 |
| 既定のステータス・テンプレートの中身・最初の Vault の見本のメモ | `templates.rs`・初めての起動（`main.rs`・firstrun） | 見本のメモとテンプレートは、英語の版を別に用意して、初めの言語で選ぶ | 中（英語の見本を書く） |
| 書き出し（HTML・PDF）に入る文 | `export.rs`・`app/export_ops.rs`（目次・「出力日」など）・`<html lang>` | 書き出しの言語は画面の言語に合わせ、`lang="en"` にする | 中 |
| トレイのメニュー | `resident.rs`（tray-icon のメニュー。起動の時に作る） | 言語を替えたら作り直す（今は起動の時だけ作るので、言語を替えても、再起動まで前の言語のまま） | 中（作り直す口を足す） |
| OS に登録する文（エクスプローラーの右クリック・ジャンプリスト・関連付けの名前） | インストーラー（`tools/dist`）・レジストリに書く所 | インストーラーの言語で決める。後から替えない | 中〜大（インストーラーの英語） |
| 更新の確認の窓・インストーラー | `self_update.rs`・`update_check.rs`・`tools/dist` | 画面の文は tr で。インストーラーは英語の版を足す | 中 |
| WebView の中（Mermaid・式のエラー、HTML ブロック） | `apps/jade-gpui/assets/webview/*.html`・`webview/engine.rs` | ページの JS の文は、ページを開くときに言語を渡して切り替える | 中（JS の側に小さな表を足す） |
| 書体・字の幅 | `theme.rs`・`pref_items.rs` の FONT_GROUPS・`style.rs` | 英語の画面の既定は Segoe UI（Windows 11 の字）。日本語の字を含む本文のために、英字の後ろに日本語の字体を並べる今の仕組みはそのまま使える。英語の文は長いので、欄の幅を数で見直す（英語の E2E の「はみ出し」で見つかる） | 中 |
| F1 のヘルプ・AI ガイド | `assets/help.md`・`assets/ai-guide.md` | 英語の版を別のファイルにして、言語で選ぶ（`help.en.md`） | 大（739 行の訳） |
| ホームページ・README・配布の説明 | `site/`・`README.md`・`tools/dist` | 英語の版を別に作る | 大 |
