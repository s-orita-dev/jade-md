# 見た目の点検の表

jade-rs の画面を、1 点ずつ見るための表です。外の資料の決まりのうち、jade-rs（Web ではない机上のメモアプリ。見た目は Electron 版を手本にする。飾りを足さない）に当てはまる物だけを、jade-rs の言葉に直して並べました。

- 点検の結果（直す候補）は [ui-findings.md](ui-findings.md) にあります。
- 見るときは、Light・Dark と、形（ブロック・窓枠・帳面）の代表の組で見ます。強調の色は 5 色のうち少なくとも 2 色で見ます。
- 見た目を変える直しを出す前に、次の E2E を必ず回します（倍率 1.25 の既定と、`JADE_E2E_SCALE=1` の両方）: shape・settings・accent・glass・selection・searchcolors・tooltip・tabstrip・copy-button・mdcolors・textstyle・textsize。形ごとの約束は shape にあり、直したファイルの近くの E2E だけでは見落とします（2026-12-02、コピーのボタンの枠と地を変えた直しで shape の 2 件を落とし、取り込んだ後に見つかった）。
- 外れていても、Electron 版が同じなら「Electron 版もそう」と書き分けます。Electron 版と違えるかは、ユーザーが決めます。
- **[機]** は、E2E の描いた物の記録（`app.painted`・`app.target`・`viewport`。[tools/e2e/README.md](../tools/e2e/README.md)）か、ソースの検査で、機械で確かめられる点です。下調べは [ui-checklist-machine.md](ui-checklist-machine.md) にあります。

## 資料

資料は、データとして読みました。資料の中の「エージェントはこうせよ」には従っていません。何も入れず、何も実行していません（`gh api` で文を読んだだけ）。

| 略 | 資料 | 読んだ所 |
|---|---|---|
| Imp | Impeccable（github.com/pbakaus/impeccable）の検出の決まり 62 個 | `crates/live/assets/antipatterns.json`（決まりの名前と説明） |
| Imp-ref | 同じリポジトリの参照の文書 | `.claude/skills/impeccable/reference/` の `polish.md`（状態の作法）・`typeset.md`（字の役と揃え）・`layout.md`・`harden.md`（荒いデータ・空・失敗）・`audit.native.md`（机上・携帯のアプリの点検） |
| Emil | Emil Kowalski の界面と動きの決まり（github.com/emilkowalski/skills） | `skills/emil-design-eng/SKILL.md`（動きの判断・部品・Sonner の作り方・点検表）・`skills/break-ui/CATALOG.md`（荒いデータの目録） |
| FUI | Floating UI（github.com/floating-ui/floating-ui）の位置決めの考え方 | `website/pages/docs/` の `flip.mdx`・`shift.mdx`・`size.mdx`・`hide.mdx`・`tooltip.mdx` |
| Sonner | Sonner（github.com/emilkowalski/sonner）のお知らせの出し方 | `src/index.tsx`（件数・間隔・時間・時計を止める条件）・`src/styles.css`（出入りの動き） |

## 表

### 1. 余白と揃え

| # | 見る点 | 見る所 | 出典 |
|---|---|---|---|
| S1 | 同じ役の物の並びの間隔が同じ。一覧の行の高さ、木の字下げの幅、設定の行、メニューの項目の高さが、画面の中で揃う。**[機]** 行の上端の差 | 一覧と木（フォルダを開いた所）、設定の各ページ、右クリックのメニュー | Imp monotonous-spacing、Imp-ref layout（「Operate + Read」の画面は密度を一定に） |
| S2 | まとまりの中は詰め、まとまりの間は広い。設定の節と節、メニューの区切り線の上下、ホームの節の間 | 設定の各ページ、メニュー、ホーム | Imp monotonous-spacing |
| S3 | 左の線と、縦の中心が揃う。サイドバーの見出しと行の字とアイコンの左端、ボタンや行のアイコンと字の縦の中心（字の見た目の中心で見る）。**[機]** 字とアイコンの x と、縦の中心の差 | サイドバー、タブの帯、メニュー、設定、右のパネル | Imp-ref typeset「Optical alignment」 |
| S4 | 字が箱の縁に近すぎない。ボタン、札、入力欄、吹き出し、お知らせの内側に余白がある（横 8px 以上を目安）。**[機]** 字の枠と、地の四角の枠の差 | ボタンの並ぶ所すべて、お知らせ、吹き出し | Imp cramped-padding |
| S5 | 本文が窓の端に付かない。狭い窓、サイドバーを閉じた時、拡大した時も、本文の左右に余白がある。**[機]** 本文の字の x と窓の幅 | 本文（窓を狭くして） | Imp body-text-viewport-edge |
| S6 | 箱の中に、枠の付いた箱を重ねない（入れ子の箱で区切らず、余白と字の大きさで区切る） | 設定の各ページ、確認の画面、右のパネル、ホーム | Imp nested-cards |
| S7 | 表のセルの中身の 1 行目が、行の中でそろう。セルの頭がタグの札・リンク・コード・太字でも、札だけ 1 行下に落ちない。札の左の端が、見出しの字の左の端より左に出ない。狭い窓で、ほかの列が折り返す時に見る。**[機]** セルの中の字の上の端（`tools/e2e/cases/table-cell-align.test.mjs`） | 本文の表（窓を狭くして、コピーボタンの付く列にタグだけのセル） | 親が実機で見つけた（2026-12-02） |
| S8 | 倍率 100% の画面でも、同じ役の四角の大きさと位置が 1 画素もずれない（4 つ並んだ四角の 1 つだけ 26×25、入力欄が罫線より 1px 右、など）。125% では丸めで隠れることがあるので、100% と 125% の両方で見る。**[機]** 倍率を決めた E2E（`JADE_E2E_SCALE`）の四角の枠 | ブロックの形の状態の帯の札、ブロックの形の表のセルの入力欄 | 親が見つけた（2026-12-02。docs/ui-findings.md に e2e-foundation が書いた 100% の見え方） |
| S9 | 同じ段に並ぶアイコンの端がそろう。一番上の段の、ペインの道具の組（鍵・分割・「…」）の右の端は窓の持ち場の 4px 左（目次と窓のボタンの間と同じ）、サイドバーの歯車の右の端は検索の行の新規フォルダの右の端。窓の持ち場に接しないペインの道具は、帯の右の端から同じだけ内。**[機]** 持ち場の約束（`tools\e2e\topbar.mjs` の topRowProblems: 道具の組と窓の持ち場の間・歯車と新規フォルダの右の端）。確かめ方: 一番上の 140px を切り抜き、右の端を縦に見る。分割・情報パネルの開閉・共有中で見る（情報パネルを開いた形と共有中は、topRowProblems がまだ使えない。[ui-findings.md](ui-findings.md) の 26） | 一番上の段（分割の左右、サイドバーの開閉、情報パネルの開閉）、サイドバーの頭と検索の行 | ユーザーが実機で見つけた（2026-12-02。同じ段のアイコンが右にそろっていない） |
| S10 | 段をまたいで、横の線の高さがそろう。窓枠の本文の枠の上の線は、サイドバーの検索の欄の上の端と同じ高さ。片方の値だけ動かさない（app/titlebar.rs の SIDE_HEAD_H から両方を出す）。**[機]** 描いた四角の線の y と `search-field` の上の端（shape.test.mjs の「窓枠の上の線の高さ」、±1px）。確かめ方: 窓枠の形で、ホーム・タブあり・分割・800×480 で、切り抜いた帯の線の y を比べる | 窓枠の本文の枠と、サイドバーの検索の欄。情報パネルの箱の上の線も並べて見る | ユーザーが実機で見つけた（2026-12-02。枠の上の線が検索の欄の上の線とそろっていない） |

### 2. 字

| # | 見る点 | 見る所 | 出典 |
|---|---|---|---|
| T1 | 大きさの段がはっきりしている。題、見出し、本文、補足（日付・件数）の段が見分けられる。大きさだけに頼らず、太さと色で役を分ける。同じ役の字の太さがばらつかない | ホーム、右のパネル、設定、ヘルプ、本文の見出し | Imp flat-type-hierarchy、Imp-ref typeset「Set the system」 |
| T2 | 字が小さすぎない。読む字は 12px 以上、押せる物の字は 11px 以上（論理 px、倍率 100%）。**[機]** 字の大きさ | 補足の字（日付、件数、札、キーの印、状態の帯） | Imp tiny-text、undersized-ui-text |
| T3 | 複数行の字の行の高さが 1.3 倍以上（本文は 1.5〜1.7 倍）。**[機]** 行の間隔 | 確認の画面の説明、お知らせ、設定の説明、ヘルプ | Imp tight-leading |
| T4 | 本文の 1 行が長すぎない。広い窓でも、本文の幅の上限が効く。**[機]** 1 行の字数 | 本文（窓を広くして） | Imp line-length |
| T5 | 見出しの上の余白が、下の余白より広い（見出しが、次の中身にくっつく）。**[機]** | 本文の見出し、設定の節の見出し、ヘルプ | Imp heading-rhythm |
| T6 | 欄に収まらない字は「…」で切る（`crate::ellipsis`）。切れ端を見せない、隣の物に重ならない。長い名前、多い件数、深い階層、日本語と英語の混ざった名前で見る。**[機]** 字の枠と欄の枠 | タブ、一覧、パンくず、右のパネル、ホームの最近の一覧、Ctrl+P の結果（`tools\visual\stress.ps1`） | Imp text-overflow、Emil break-ui の目録（長い名前、空白の無い日本語、1 件と多数） |
| T7 | 字が別の物の下に隠れない（お知らせ、吹き出し、スクロールバー、つまみ、検索の小窓）。**[機]** 字の枠と、手前に描いた四角の重なり | 本文の右端、一覧の右端、お知らせが出ている時 | Imp text-occlusion |

### 3. 色とコントラスト

| # | 見る点 | 見る所 | 出典 |
|---|---|---|---|
| C1 | 読む字のコントラストが 4.5:1 以上（大きい字は 3:1）。補足の字や、入力欄の案内（空のときの薄い字）も、読む必要があれば 4.5:1。飾りの字でも 3:1 を下回らない。Light と Dark の両方で見る。**[機]** 字の色と、その下の地の色の比 | 一覧の日付、ホームの補足、設定の説明、入力欄の案内、状態の帯 | Imp low-contrast、Imp-ref audit.native（「どちらの明るさでも」） |
| C2 | 色の地の上の字が灰色で沈まない。選んだ行（ベタ塗り）、選んだタブ、強調の色のボタンの上の補足の字・アイコン。強調の色 5 色のすべてで。**[機]** | 一覧の選んだ行、選んだタブ、設定の既定のボタン | Imp gray-on-color |
| C3 | 無効の物は、押せないと分かり、なお読める（3:1 程度）。押せる物と取り違えない。**[機]** | 設定の切り替えの効かない項目、メニューの効かない項目、確認の画面 | Imp-ref polish「disabled」 |
| C4 | すりガラスの上の字が、下の本文や画像が透けても読める。Light と Dark で、濃い本文と画像の上で見る | ガラスの帯（上の帯、パレット、メニュー） | Imp low-contrast（ユーザーの言葉「すりガラスの色の見え方には気をつけて」） |
| C5 | 影は柔らかい 1 つだけ。色の付いた光る影、ずれた硬い影、細い枠と広い影を並ぶ物ごとに付けることをしない。浮く物（メニュー、パレット、確認の画面）だけに影 | Dark のメニュー、パレット、お知らせ、選んだ物 | Imp dark-glow、hard-offset-shadow、gpt-thin-border-wide-shadow |
| C6 | 色・角丸・字の大きさを直書きしない。`theme`・`style`・`shape` の関数から取る。**[機]** ソースの検査 | ソース | Imp design-system-color・radius・font-size・font |
| C7 | 同じ役の線と枠の濃さが、画面ごとに違わない（区切り線、入力欄の枠、箱の枠）。**[機]** 線の四角の色 | 一覧、設定、ダイアログ、右のパネルの区切り線 | Imp-ref polish「one-off implementation」 |
| C8 | 一致の印（Ctrl+F・パレット・Ctrl+P の当たり）の地の上の字が読める。濃い黄の地に黄の字のように、地と字が同じ色の系統で沈まない。Light・Dark・ブロック・窓枠と、強調の色で見る。**[機]** 当たりの字の色と、その下の地の色の比 | Dark・ブロックのコマンドパレットの当たり、Ctrl+F の当たり | 親が見つけた（2026-12-02） |

### 4. 状態

| # | 見る点 | 見る所 | 出典 |
|---|---|---|---|
| St1 | 乗せた、押した、選んだ、フォーカスの 4 つが見分けられる。選んだ物に乗せた時も、選んだ物だと分かる。**[機]** 状態ごとの地の色 | 一覧の行、タブ、メニュー、ボタン、設定の選び | Imp-ref polish「Interaction and state」 |
| St2 | キーボードで動かした時に、今どこにいるかが見える（Tab、矢印） | 設定、確認の画面、パレット、検索の結果、Ctrl+P | Imp-ref polish（フォーカスを見えるように）、audit.native（フォーカスの順） |
| St3 | 同じ状態が、どの部品でも同じ見た目。メニュー、パレット、候補の窓、Ctrl+P で、選んだ行の色・角丸・余白が同じ。**[機]** | メニュー、パレット、候補の窓、Ctrl+P | Imp-ref polish「one-off implementation」 |
| St4 | 空の状態で、何も無いと分かり、次にすることが分かる。飾りの絵は足さない | フォルダを開いていない時、メモ 0 件、検索 0 件、タグ無し、履歴無し、最近の一覧が空 | Imp-ref harden「Empty」、Emil break-ui（0 件） |
| St5 | 待つ間に何かが出る。出たり消えたりでちらつかない | 大きい Vault の最初の読み込み、画像の読み込み、書き出し | Imp-ref harden、polish「loading」 |
| St6 | 失敗が見て分かる（空の箱にしない）。開けない画像、無いリンク先、保存の失敗 | 画像のタブ、本文の中の画像、リンク | Imp broken-image、Imp-ref harden「Error Handling」 |
| St7 | 足りないときに畳む・省くのは、本当に入らないときだけで、順番が決まっている。一番上の段は、① タブの並びを選んだタブ 1 枚まで縮める → ② 掴み代を 56px から 16px まで縮める → ③ ＋・鍵・分割を「…」に畳む。境の幅で、畳む・戻すを行き来しない（描き直しが続かない）。**[機]** topbar.mjs の「たたむのが早すぎないか」（並べる幅があるのに「…」なら破れ）と、topbar.test.mjs の「…にたたむ境」（窓を 10px ずつ狭める）。確かめ方: 分割で、窓を 1280 から 760 まで狭め、また広げる。広げる向きは機械でまだ見ていない | 一番上の段（分割の右のペイン、情報パネルを開いた時、文字の大きさの最大） | ユーザーが実機で見つけた（2026-12-02。分割で「…」に畳むのが早すぎる） |
| St8 | 空の状態でも、部品は 1 つ以上ある時と同じ所から始まる。タブが 0 枚のときの＋の左の端は、タブ 1 枚のときの最初のタブの左の端と同じ。**[機]** topbar.test.mjs の「タブが無いときの＋の左の端」（形 3 つ × サイドバーの開閉、±1px）。確かめ方: ホームと、タブ 1 枚を、同じ形で切り抜いて重ねる | 一番上の段（ホーム、全部のタブを閉じた後、分割の片方が空のとき） | ユーザーが実機で見つけた（2026-12-02。タブ 0 枚のとき＋が左端に無い） |

### 5. 押せる物の大きさと当たり

| # | 見る点 | 見る所 | 出典 |
|---|---|---|---|
| H1 | 小さいアイコンのボタン（タブの ×、パネルの開閉、お知らせの ×、一覧の上の道具）の当たりが 24px 四方以上で、見た目より狭くない。**[機]** `app.target` の大きさ | タブの帯、一覧の上、右のパネル、お知らせ | Imp-ref audit.native「Touch targets」（44pt は指で触る画面の値なので、机上の 24px に読み替えた） |
| H2 | 隣り合う押せる物の間に、押せない隙間が無い。乗せた色が、隙間を通る時にちらつかない。乗せた色の出る範囲と、押して効く範囲が同じ。**[機]** 当たりの枠が隙間無く並ぶか | 一覧の行と行、タブとタブ、メニューの項目、お知らせの重なり | Emil（Sonner の作り方 4「重ねたお知らせの隙間を埋めて、乗せた状態を保つ」） |

### 6. 動き

| # | 見る点 | 見る所 | 出典 |
|---|---|---|---|
| M1 | 長さ: 吹き出しは 125〜200ms、メニューは 150〜250ms、確認の画面は 200〜500ms。確認の画面とお知らせのほかは 300ms 未満。**[機]** 動きの記録（`motion.rs` の e2e_note） | メニュー、パレット、確認の画面、お知らせ、サイドバーの開閉 | Emil「How fast should it be?」 |
| M2 | 緩急: 出る時は出だしの速い曲線（ease-out）。出だしの遅い曲線（ease-in）、跳ねる・弾む曲線を使わない。飾りの脈打ち・点滅を足さない（カーソルを除く）。**[機]** | `motion.rs` | Emil「What easing should it use?」、Imp bounce-easing、pulsing-dot |
| M3 | 出る向きが出どころに合う。上へ開いたメニューは下から出る。お知らせは出てきた向きへ消える。閉じるのは開くより速い | 窓の下端の近くで開いたメニュー、お知らせ | Emil「Make popovers origin-aware」「Asymmetric enter/exit timing」、Sonner の出入り |
| M4 | 途中で向きを変えられる。開いている途中で閉じたら、その場から戻る。乗せた色の移りが、離れた所から始め直さない | サイドバー、右のパネルの開閉を素早く 2 回 | Emil「Use CSS transitions over keyframes for interruptible UI」 |
| M5 | 動きを減らす設定（Windows の「アニメーション効果」、設定「動き」）で、動きが消えるか、薄く出すだけになる | 設定「動き」をオフにして、M1 の所 | Emil「prefers-reduced-motion」 |
| M6 | 吹き出しは、最初の 1 つだけ待ってから出る。続けて隣に乗せた時は待たずに出る | タブの帯、一覧の上の道具、状態の帯 | Emil「Tooltips: skip delay on subsequent hovers」、FUI tooltip |
| M7 | 動きの最後に、薄いまま・ずれたまま残らない。**[機]** 動きの後の不透明度 | M1 の所 | Imp content-hidden-at-rest |

### 7. 位置決め

| # | 見る点 | 見る所 | 出典 |
|---|---|---|---|
| P1 | 窓の右端・下端の近くで開いた物が、反対側に開く。**[機]** 出た物の枠と `viewport` | 右クリックのメニュー（一覧の下の方、本文の右下、タブの右端）、候補の窓（本文の最後の行で `[[`） | FUI flip |
| P2 | 向きを替えても入らない物は、窓の中に寄せて収める。出した元との間は 4〜8px で一定。**[機]** | 狭い窓で開いたメニュー、色の箱 | FUI shift、offset |
| P3 | 窓より高い物は、窓の高さで切ってスクロールさせる。**[機]** | 長いメニュー（テンプレートの多い時）、候補の窓、低い窓 | FUI size |
| P4 | 出した元がスクロールで見えなくなった時、窓の大きさを変えた時に、宙に浮いたまま残らない（閉じるか、ついて行く） | 本文の吹き出し、候補の窓を出してホイール | FUI hide |
| P5 | 囲む欄の縁で切れない。狭いペインの中の吹き出し・小窓が、ペインの縁で切れない。**[機]** | 分割した狭いペインで Ctrl+F、リンクの吹き出し | Imp clipped-overflow-container |
| P6 | 重ねた窓（パレット、Ctrl+P、メニュー、候補の窓）の縁に、後ろの字が透けない。縁の線が途切れない。倍率 125% で、窓枠・ブロック、Light・Dark、すりガラスの有り無しで見る。**[機]** 倍率を決めた E2E の画素（`JADE_E2E_SCALE`。`tools/e2e/cases/overlay-edge.test.mjs`） | Ctrl+Shift+P の結果の箱の上の縁（後ろにタブの帯の字がある所） | 親が実機で見つけた（2026-12-02） |
| P7 | 部品は役ごとの持ち場に置き、ほかの持ち場に入らない。一番上の段は、左上のトグル、サイドバーの頭の右の端の歯車、検索の行の右の 3 つ（並び順・新規メモ・新規フォルダ）、右上の窓の持ち場（目次と窓のボタン）。どの幅・どの状態でも、タブ・＋・道具が窓の持ち場と左の持ち場に入らず、ボタンどうし・ボタンとタブが重ならない。**[機]** topRowProblems（持ち場の四角との重なり・歯車の段・検索の行の並び）。確かめ方: 幅 760〜1920 と、分割・閲覧専用・サイドバーを閉じた時で切り抜いて見る | 一番上の段、サイドバーの頭と検索の行 | ユーザーが実機で見つけた（2026-12-02。歯車と 3 つのボタンの置き場所） |

### 8. お知らせ

| # | 見る点 | 見る所 | 出典 |
|---|---|---|---|
| N1 | 出る場所が一定で、打っている所やボタンを隠さない。長い文は折り返し、ボタンと重ならない | 本文の下の方を打っている時、長いお知らせ | Sonner（決まった隅に出す。`VIEWPORT_OFFSET`）、Imp text-occlusion、text-overflow |
| N2 | 重なり方: 件数の上限、間隔が一定、新しい物の場所が決まっている | お知らせを続けて出す（メモを続けて消す） | Sonner `VISIBLE_TOASTS_AMOUNT`・`GAP` |
| N3 | 消える時間: ふつうは数秒、ボタン付きは長め、エラーは残す。乗せている間と、窓が裏にある間は時計を止める | 「元に戻す」付きのお知らせに乗せて待つ。窓を裏にして待つ | Sonner `TOAST_LIFETIME`、時計を止める条件（乗せた・触っている・裏にある） |

### 9. 一貫性

| # | 見る点 | 見る所 | 出典 |
|---|---|---|---|
| K1 | 右クリックのメニュー（一覧、タブ、本文、表、画像）の行の高さ、字、選んだ色、角丸、影、区切り線が同じ。**[機]** | 5 つのメニュー | Imp-ref polish「one-off implementation」 |
| K2 | ダイアログ（確認、名前の変更、テンプレート、変数、メモの移動）の幅、余白、ボタンの並びと既定のボタンの見た目が同じ | 各ダイアログ | Imp-ref polish |
| K3 | 入力欄（一覧の検索、Ctrl+F、パレット、Ctrl+P、設定、名前の変更）の高さ、枠、フォーカスの見た目が同じ | 各入力欄 | Imp-ref polish |
| K4 | アイコンの線の太さと大きさが揃う（違う組のアイコンを混ぜない） | 一覧の上、タブの帯、右のパネル、メニュー | Imp-ref audit.native「Icon drift」 |
| K5 | 形（ブロック・窓枠・帳面）とテーマを替えても、上の点が崩れない | 代表の組（Light・ブロック、Dark・窓枠、帳面） | ユーザーの言葉（「ユーザーの設定の組でも見る」） |
| K6 | 形（窓枠・ブロック・帳面）を替えても、同じ部品は同じ段・同じ縦の真ん中・同じ左右の順に並ぶ。タブ・＋・鍵・分割は、どの形でも一番上の段にあり、縦の真ん中は目次と同じ。形の違いは、線と塗りと箱の形だけにする（並びを形ごとに変えない）。**[機]** topbar.test.mjs の「窓枠の形で、タブ・＋・鍵・分割を閉じるの縦の真ん中は目次と同じ」（±1px）と、tabstrip.mjs の帯の約束。確かめ方: 同じ状態を 3 つの形で撮り、帯を縦に重ねて比べる | 一番上の段、場所の行、共有中の一番上の段 | ユーザーが実機で見つけた（2026-12-02。枠の形とブロックの形でタブ・＋・鍵の位置が違う） |

点の数: 54。

## 採らなかった点

### 好みの問題として、ユーザーに選んでもらう点（採らない側）

資料の決まりのうち、Electron 版の作りやユーザーの言葉と食い違う物です。表には入れず、[ui-findings.md](ui-findings.md) の「選んでもらう物」の節に、今の様子と一緒に出します。

| 資料の決まり | 食い違い |
|---|---|
| Emil「キーで出す物、1 日に何百回も使う物は動かさない」（コマンドパレット、Ctrl+P） | Electron 版はパレットに mo-pop-down（0.14 秒）を付けている。jade-rs も同じ |
| Emil「減らす設定でも、薄く出す動きは残す」 | Electron 版・jade-rs は、減らす設定で動きを全部止める |
| Emil「押した物を 0.97 倍に縮める」 | Electron 版に無い。GPUI は要素を縮められない（`motion.rs` の Pop の注）。飾りを足さない方針とも合わない |
| Emil「並ぶ物を少しずつずらして出す（stagger）」 | 飾りを足すことになる |
| Imp cream-palette（クリーム色の地） | ユーザーが 2026-12-01 に Light の地を紙の色寄りに決めた |
| Imp ai-color-palette（紫・藍） | 強調の色の 5 色はユーザーが選んだ |
| Imp overused-font | 字体は Electron 版に合わせ、ユーザーが設定で選ぶ |
| Imp side-tab、border-accent-on-rounded（角の丸い箱の片側だけの太い線） | 引用・コールアウトの左の線は Electron 版の見た目で、Markdown のならわし。手本どおりに残す |

### 62 の決まりの仕分け

(a) 当てはまる、(b) Web だけの話・jade-rs にその物が無い、(c) ユーザーの好み・手本と逆なので採らない。

| 決まり | 分け | 表の点・理由 |
|---|---|---|
| side-tab | c | 引用・コールアウトの線は手本どおり |
| border-accent-on-rounded | c | 同上 |
| overused-font | c | 字体は手本とユーザーの設定 |
| flat-type-hierarchy | a | T1 |
| gradient-text | b | 字に階調を付ける所が無い |
| ai-color-palette | c | 強調の色はユーザーが選んだ |
| cream-palette | c | Light の地はユーザーが紙の色寄りに決めた |
| nested-cards | a | S6 |
| monotonous-spacing | a | S1、S2 |
| bounce-easing | a | M2 |
| pulsing-dot | a | M2 |
| blinking-cursor | b | 宣伝の画面の飾りの話。本文のカーソルは本物の入力 |
| shape-assembled-illustration | b | 絵を描く所が無い（足さない） |
| organic-clip-path | b | CSS の話 |
| buried-raster | b | CSS の話 |
| hard-offset-shadow | a | C5 |
| dark-glow | a | C5 |
| radial-halo | b | 宣伝の画面の背景の話 |
| radial-spotlight-glow | b | 同上 |
| marquee | b | 流れる帯が無い |
| icon-tile-stack | b | 宣伝のカードの話 |
| italic-serif-display | b | 宣伝の見出しの話 |
| hero-eyebrow-chip | b | 同上 |
| kicker-above-heading | b | 同上（英字の大文字の話） |
| numbered-section-labels | b | 同上 |
| em-dash-overuse | b | 宣伝の文の話。文言は Electron 版に合わせる |
| marketing-buzzword | b | 同上 |
| aphoristic-cadence | b | 同上 |
| oversized-h1 | b | 宣伝の見出しの話 |
| extreme-negative-tracking | b | 字の間を詰める所が無い |
| broken-image | a | St6 |
| script-error | b | Web の話（jade-rs のエラーは errors.log） |
| content-hidden-at-rest | a | M7 |
| edge-flush-cards | b | 横に流すカードの列が無い（タブの帯の端は T6・S3 で見る） |
| text-occlusion | a | T7、N1 |
| first-viewport-column-overflow | b | 宣伝の画面の段組みの話 |
| gray-on-color | a | C2 |
| low-contrast | a | C1、C4 |
| line-length | a | T4 |
| cramped-padding | a | S4 |
| body-text-viewport-edge | a | S5 |
| tight-leading | a | T3 |
| skipped-heading | b | HTML の見出しの順と読み上げの話 |
| heading-rhythm | a | T5 |
| justified-text | b | 両端揃えを使っていない |
| straggler | b | CSS の text-wrap の話 |
| unbalanced-heading | b | 同上 |
| tiny-text | a | T2 |
| undersized-ui-text | a | T2 |
| all-caps-body | b | 大文字だけの文が無い（日本語） |
| wide-tracking | b | 字の間を広げる所が無い |
| text-overflow | a | T6、N1 |
| repeated-container-text | a | 一覧・右のパネルで同じ文を 3 回出していないかを T1 と一緒に見る（点にはしない） |
| clipped-overflow-container | a | P5 |
| design-system-font | a | C6 |
| design-system-color | a | C6 |
| design-system-radius | a | C6 |
| design-system-font-size | a | C6 |
| gpt-thin-border-wide-shadow | a | C5 |
| repeating-stripes-gradient | b | 縞の地が無い |
| codex-grid-background | b | 方眼の地が無い |
| theater-slop-phrase | b | 宣伝の文の話 |

数: (a) 27、(b) 30、(c) 5。

### Emil の決まりの仕分け

`skills/emil-design-eng/SKILL.md` の節ごとです。

| 節 | 分け | 表の点・理由 |
|---|---|---|
| Should this animate at all?（よく使う物、キーで出す物は動かさない） | c | 好みの節へ（手本はパレットを動かす） |
| What is the purpose? | a | M1〜M3 の前提（動きに役目があるか） |
| What easing should it use? | a | M2 |
| How fast should it be? | a | M1 |
| Perceived performance（続けての吹き出しは待たない） | a | M6 |
| Spring Animations | b | GPUI に無い。手本も使っていない |
| Buttons must feel responsive（縮める） | c | 好みの節へ |
| Never animate from scale(0) | b | GPUI は要素を縮めない |
| Make popovers origin-aware | a | M3 |
| Tooltips: skip delay on subsequent hovers | a | M6 |
| Use CSS transitions over keyframes | a | M4 |
| Use blur to mask imperfect transitions | b | CSS の話 |
| @starting-style、CSS Transform、clip-path、3D | b | CSS の話 |
| Gesture and Drag Interactions | b | 指で払う操作が無い |
| Performance Rules（transform と opacity だけを動かす） | b | GPUI は毎こま描き直すので、CSS の話はそのまま当てはまらない（速さは `docs/PERF.md` で見る） |
| prefers-reduced-motion | a・c | M5（減らす設定で消えるか）は採る。「フェードは残す」は好みの節へ |
| Touch device hover states | b | 指で触る画面の話 |
| The Sonner Principles（隙間を埋めて乗せた状態を保つ、裏にある間は時計を止める） | a | H2、N3 |
| Asymmetric enter/exit timing | a | M3 |
| Stagger Animations | c | 好みの節へ |
| Review Checklist（transition: all など） | b | CSS の書き方の話。中身は M1〜M3 に入れた |
| break-ui の目録（長い名前、1 件・0 件・多数、同じ名前） | a | T6、St4 |
