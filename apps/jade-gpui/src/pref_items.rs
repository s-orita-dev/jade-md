//! 設定画面の項目の一覧（Electron 版の renderer/prefs.js の ITEMS と index.html の設定画面。GPUI に依存しない部分）。
//! 1 項目 1 行で書くと、設定画面の欄（ページ・見出しの下に並ぶ）がそろう。新しい項目は、ここに足すだけでよい。
//! 項目名（key）と既定値は Electron 版と同じ（prefs.rs が ui-state.json の prefs に、そのまま持つ）。
//! 今の jade-gpui で効く項目だけを並べる（ほかの項目は、その機能を作るときに足す）
//! 画面に出す文は n_("…") で書き、描く所（app/settings.rs）で tr で引く（docs/i18n.md）

use crate::i18n::n_;

/// 設定画面のページ（左の一覧の順）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Look,
    Editor,
    Memo,
    List,
    Window,
    Info,
}

impl Page {
    pub const ALL: [Page; 6] = [
        Page::Look,
        Page::Editor,
        Page::Memo,
        Page::List,
        Page::Window,
        Page::Info,
    ];

    /// 左の一覧に出す名前（Electron 版と同じ）
    pub fn label(self) -> &'static str {
        match self {
            Page::Look => n_("外観"),
            Page::Editor => n_("本文"),
            Page::Memo => n_("メモとタブ"),
            Page::List => n_("一覧"),
            Page::Window => n_("ウィンドウ"),
            Page::Info => n_("情報"),
        }
    }
}

/// 欄の種類
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    /// オン・オフ（チェックの横に `text` を出す）
    Toggle { text: &'static str, def: bool },
    /// 選択肢から選ぶ（値, 表示）
    Select {
        options: &'static [(&'static str, &'static str)],
        def: &'static str,
    },
    /// 選択肢がフォルダの一覧（先頭に「（空の値）= `none`」を置く）
    Folder { none: &'static str },
    /// 数（値を直接入れる欄）。`slider` はその左にスライダーを置く項目（Electron 版の SIZES）。
    /// そうでない項目（Electron 版の ITEMS の number）は、欄の左右の − ＋ で `step` ずつ変える
    Number {
        min: f64,
        max: f64,
        step: f64,
        unit: &'static str,
        def: f64,
        slider: bool,
    },
    /// フォント（FONT_GROUPS から選ぶ。`latin` は英字のフォントの欄。空の値はテーマの既定・日本語と同じフォント）
    Font { latin: bool },
    /// 1 行の文字
    Line { placeholder: &'static str },
    /// 複数行の文字（1 行に 1 つ。行ごとの入力欄にする）
    Lines { def: &'static str },
}

/// 設定の項目 1 つ
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Item {
    /// prefs の項目名（Electron 版と同じ）
    pub key: &'static str,
    pub page: Page,
    /// ページの中の見出し
    pub group: &'static str,
    /// 項目名（左の列）
    pub label: &'static str,
    pub kind: Kind,
    /// 欄の下に出す短い説明（空なら出さない）
    pub hint: &'static str,
    /// 項目名の横の ⓘ にマウスを乗せると出す詳しい説明（空なら ⓘ を出さない。Electron 版の tip）
    pub tip: &'static str,
    /// 変えたら、メモを読み直す（除外するもの・ツリーに出す拡張子）
    pub rescan: bool,
}

const fn item(
    key: &'static str,
    page: Page,
    group: &'static str,
    label: &'static str,
    kind: Kind,
) -> Item {
    Item {
        key,
        page,
        group,
        label,
        kind,
        hint: "",
        tip: "",
        rescan: false,
    }
}

const fn hinted(it: Item, hint: &'static str) -> Item {
    Item { hint, ..it }
}

const fn tipped(it: Item, tip: &'static str) -> Item {
    Item { tip, ..it }
}

impl Item {
    /// 短い説明（hint）に加えて、ⓘ の詳しい説明を付ける
    const fn with_tip(self, tip: &'static str) -> Item {
        tipped(self, tip)
    }
}

const fn rescan(it: Item) -> Item {
    Item { rescan: true, ..it }
}

const fn toggle(text: &'static str) -> Kind {
    Kind::Toggle { text, def: false }
}

/// スライダーの付いた数の欄（Electron 版の index.html の input[type=range] と同じ範囲・刻み・既定値）
const fn number(min: f64, max: f64, step: f64, unit: &'static str, def: f64) -> Kind {
    Kind::Number {
        min,
        max,
        step,
        unit,
        def,
        slider: true,
    }
}

/// 外観の「すりガラス」（Electron 版と同じく、テーマの見出しの中の形の下に置くので、ITEMS には入れない。settings.rs が描く）
pub const GLASS: Item = hinted(
    item(
        "windowGlass",
        Page::Look,
        n_("テーマ"),
        n_("すりガラス"),
        toggle(n_("ウィンドウをすりガラスにする")),
    ),
    n_(
        "後ろのデスクトップが透けて見えます。PC によってはすりガラスが描かれず、色が薄く見えるので、そのときはオフにしてください",
    ),
);

/// 言語の欄の説明。「システムに合わせる」の今の動き（i18n.rs の FOLLOW_OS）と食い違わないように、2 つを持つ
const LANGUAGE_HINT: &str = if crate::i18n::FOLLOW_OS {
    n_("システムに合わせる: Windows の表示言語が日本語なら日本語、ほかは英語で表示します")
} else {
    n_(
        "システムに合わせる: 今は日本語で表示します。英語への訳が済んだら、Windows の表示言語に合わせます",
    )
};

/// 設定画面の項目（ページ・見出しの順に並べる）
pub const ITEMS: &[Item] = &[
    // （jade-rs）画面の言語（docs/i18n.md。Electron 版に無い）。英語の人が日本語の画面でも見つけられるよう、項目名は
    //   「言語 / Language」と両方で書き、値の「日本語」「English」は、その言語自身の名前で書く（訳さない）
    //   説明の文は LANGUAGE_HINT
    hinted(
        item(
            crate::i18n::PREF_KEY,
            Page::Look,
            n_("言語"),
            n_("言語 / Language"),
            Kind::Select {
                options: &[
                    ("system", n_("システムに合わせる")),
                    ("ja", "日本語"),
                    ("en", "English"),
                ],
                def: "system",
            },
        ),
        LANGUAGE_HINT,
    ),
    // 外観（テーマは settings.rs が先に描く）
    item(
        "uiFont",
        Page::Look,
        n_("画面"),
        n_("フォント（日本語）"),
        Kind::Font { latin: false },
    ),
    item(
        "uiFontLatin",
        Page::Look,
        n_("画面"),
        n_("フォント（英字）"),
        Kind::Font { latin: true },
    ),
    item(
        "uiSize",
        Page::Look,
        n_("画面"),
        n_("文字サイズ"),
        number(12.0, 17.0, 1.0, "px", 14.0),
    ),
    hinted(
        item(
            "motion",
            Page::Look,
            n_("画面"),
            n_("動き"),
            Kind::Toggle {
                text: n_("画面の出し入れに動きを付ける"),
                def: true,
            },
        ),
        n_("メニュー・ダイアログ・サイドバーを出し入れするとき"),
    )
    .with_tip(
        n_("Windows の設定で「アニメーション効果」をオフにしているときは、ここがオンでも動きません"),
    ),
    // 本文（Electron 版の pane-editor）
    item(
        "docFont",
        Page::Editor,
        n_("文字"),
        n_("フォント（日本語）"),
        Kind::Font { latin: false },
    ),
    item(
        "docFontLatin",
        Page::Editor,
        n_("文字"),
        n_("フォント（英字）"),
        Kind::Font { latin: true },
    ),
    item(
        "docSize",
        Page::Editor,
        n_("文字"),
        n_("文字サイズ"),
        number(12.0, 22.0, 1.0, "px", 16.0),
    ),
    item(
        "titleSize",
        Page::Editor,
        n_("文字"),
        n_("タイトルの文字サイズ"),
        number(18.0, 40.0, 1.0, "px", 28.0),
    ),
    item(
        "lineHeight",
        Page::Editor,
        n_("レイアウト"),
        n_("行間"),
        number(1.2, 2.6, 0.05, n_("倍"), 1.8),
    ),
    item(
        "pageWidth",
        Page::Editor,
        n_("レイアウト"),
        n_("本文の幅"),
        number(600.0, 1600.0, 20.0, "px", 900.0),
    ),
    hinted(
        item(
            "pageFit",
            Page::Editor,
            n_("レイアウト"),
            // Electron 版は「折り返し」（index.html 236 行）。オフで変わるのは折り返す位置だけでなく、本文を置く幅なので、
            //   名前を「本文の領域」にした（docs/PARITY.md の設定画面）
            n_("本文の領域"),
            Kind::Toggle {
                text: n_("編集欄の幅いっぱいに使う"),
                def: true,
            },
        ),
        n_("オフにすると、本文を上の「本文の幅」までに抑えて、左に寄せて置きます"),
    ),
    // GPUI 版だけの設定（2026-12-03 のユーザーの決め）。Electron 版はいつも折り返す（mdeditor.js 144 行の
    //   EditorView.lineWrapping）。オフの手本は、CodeMirror 6 から lineWrapping を外した動き（editor/render/hscroll.rs）
    item(
        "lineWrap",
        Page::Editor,
        n_("レイアウト"),
        n_("折り返し"),
        Kind::Toggle {
            text: n_("長い行を枠の中で折り返す"),
            def: true,
        },
    ),
    // 本文（Electron 版の pane-editor の「表示」）
    item(
        "lineNumbers",
        Page::Editor,
        n_("表示"),
        n_("行番号"),
        toggle(n_("行番号を表示する")),
    ),
    item(
        "alwaysShowMarks",
        Page::Editor,
        n_("表示"),
        n_("Markdown の記号"),
        // index.html 239 行と同じ文
        toggle(n_("記号を常に表示する")),
    ),
    item(
        "activeLine",
        Page::Editor,
        n_("表示"),
        n_("カーソルの行"),
        toggle(n_("カーソルのある行を強調する")),
    ),
    item(
        "statusBar",
        Page::Editor,
        n_("表示"),
        n_("状態の帯"),
        toggle(n_("保存の状態・文字数を、下の帯に表示する")),
    ),
    item(
        "formatBar",
        Page::Editor,
        n_("表示"),
        n_("書式ツールバー"),
        toggle(n_("本文の上に書式ツールバーを表示する")),
    ),
    tipped(
        item(
            "linkPreview",
            Page::Editor,
            n_("表示"),
            n_("リンクのプレビュー"),
            Kind::Select {
                options: &[
                    ("hover", n_("マウスを乗せると出す")),
                    ("ctrl", n_("Ctrl を押しながら乗せると出す")),
                    ("off", n_("出さない")),
                ],
                def: "hover",
            },
        ),
        n_("[[メモ]] のリンクにマウスを乗せると、リンク先のメモの中身を小さな窓に出します（[[メモ#見出し]] はその節だけ）。\n「マウスを乗せると出す」でも、Ctrl を押しながら乗せるとすぐ出ます。\n記号を見せているリンク（カーソルの行など）は、どちらでも Ctrl を押したときだけ出します"),
    ),
    // メモとタブ
    item(
        "newMemoFolder",
        Page::Memo,
        n_("新規メモ"),
        n_("保存先"),
        Kind::Folder {
            none: n_("選択中のフォルダ"),
        },
    ),
    tipped(
        item(
            "newMemoTitle",
            Page::Memo,
            n_("新規メモ"),
            n_("初期タイトル"),
            Kind::Select {
                options: &[
                    ("", n_("空欄")),
                    ("date", n_("今日の日付（2026-01-15）")),
                    ("datetime", n_("今日の日付と時刻（2026-01-15 0930）")),
                ],
                def: "",
            },
        ),
        n_("新しいメモのタイトル欄に、最初から入れておく文字です。\n空欄のまま保存すると、本文の 1 行目がタイトル（ファイル名）になります"),
    ),
    tipped(
        item(
            "templateFolder",
            Page::Memo,
            n_("新規メモ"),
            n_("テンプレートフォルダ"),
            Kind::Folder {
                none: n_("使わない")
            },
        ),
        n_("選んだフォルダのメモが、右クリックの「テンプレートから新規メモ」に並びます。\n中の %date%・%time%・%title% は、作るときに日付・時刻・タイトルに置き換わります"),
    ),
    item(
        "previewTabs",
        Page::Memo,
        n_("タブと保存"),
        n_("仮開き"),
        Kind::Toggle {
            text: n_("一覧でクリックしたファイルを仮開きする"),
            def: true,
        },
    ),
    item(
        "autoSave",
        Page::Memo,
        n_("タブと保存"),
        n_("自動保存"),
        toggle(n_("入力が止まったら自動で保存する")),
    )
    .with_tip(
        n_("新規メモ・タイトルを変えたメモ・他のアプリで更新されたメモは、確認が要るので Ctrl+S で保存します"),
    ),
    tipped(
        item(
            "autoSaveDelay",
            Page::Memo,
            n_("タブと保存"),
            n_("自動保存の間隔"),
            Kind::Number {
                min: 0.5,
                max: 10.0,
                step: 0.5,
                unit: n_("秒"),
                def: 1.5,
                slider: false,
            },
        ),
        n_("入力が止まってから保存するまでの時間です"),
    ),
    // 一覧
    rescan(hinted(
        item(
            "ignore",
            Page::List,
            n_("ツリー"),
            n_("除外するもの"),
            Kind::Lines {
                def: "node_modules",
            },
        ),
        n_("1 行に 1 つ。* が使えます（閉じると読み直します）"),
    )),
    rescan(hinted(
        item(
            "treeExts",
            Page::List,
            n_("ツリー"),
            n_("ツリーに出す拡張子"),
            Kind::Line {
                placeholder: "svg png pdf",
            },
        ),
        n_("メモ以外のファイルもツリーに出します。空白・カンマで区切ります（閉じると読み直します）"),
    )),
    item(
        "sidePath",
        Page::List,
        n_("ツリー"),
        n_("フルパス"),
        toggle(n_("フルパスをサイドバーの下に表示する")),
    )
    .with_tip(
        n_("一覧の項目にマウスを乗せると、そのメモ・フォルダの実際の場所を、サイドバーのいちばん下に小さく出します"),
    ),
    // ウィンドウ
    tipped(
        item(
            "startup",
            Page::Window,
            n_("起動"),
            n_("最初に開くもの"),
            Kind::Select {
                options: &[("restore", n_("前回のタブ")), ("welcome", n_("ようこそ画面"))],
                def: "restore",
            },
        ),
        n_("ようこそ画面にしても、未保存の下書きはタブに戻します（次の起動から効きます）"),
    ),
    tipped(
        item(
            "hotkey",
            Page::Window,
            n_("常駐"),
            n_("呼び出しのキー"),
            Kind::Select {
                options: &[
                    ("CommandOrControl+Shift+Space", "Ctrl+Shift+Space"),
                    ("CommandOrControl+Alt+Space", "Ctrl+Alt+Space"),
                    ("CommandOrControl+Shift+J", "Ctrl+Shift+J"),
                    ("CommandOrControl+Alt+J", "Ctrl+Alt+J"),
                    ("CommandOrControl+Alt+M", "Ctrl+Alt+M"),
                    ("", n_("使わない")),
                ],
                def: crate::prefs::DEFAULT_HOTKEY,
            },
        ),
        n_("他のアプリを使っているときでも、このキーで Jade を前に出します（もう一度押すと隠れます）。\n他のアプリが同じキーを使っていると登録できないので、そのときは別のキーを選んでください"),
    ),
    tipped(
        item(
            "captureHotkey",
            Page::Window,
            n_("常駐"),
            n_("書き留め窓のキー"),
            Kind::Select {
                options: &[
                    ("CommandOrControl+Shift+N", "Ctrl+Shift+N"),
                    ("CommandOrControl+Alt+N", "Ctrl+Alt+N"),
                    ("", n_("使わない")),
                ],
                def: crate::prefs::DEFAULT_CAPTURE_HOTKEY,
            },
        ),
        n_("他のアプリの上に小さな窓を出して書き留めます（Ctrl+Enter で Vault の一番上のフォルダに新しいメモとして保存。もう一度押すと隠れます）。トレイのメニューの「書き留める」でも出せます"),
    ),
    tipped(
        item(
            "closeAction",
            Page::Window,
            n_("常駐"),
            n_("× を押したとき"),
            Kind::Select {
                options: &[("tray", n_("トレイに隠す（常駐する）")), ("quit", n_("終了する"))],
                def: "tray",
            },
        ),
        n_("トレイに隠すと、呼び出しのキーやトレイのアイコンですぐ開き直せます（終了するときは、トレイのアイコンを右クリック →「終了」）。\n「終了する」にすると、× で終了し、常駐しません"),
    ),
    // 共有モード（app/share.rs）を始めたときに読む。共有中は設定画面を開けないので、変えたら次の共有モードから効く
    tipped(
        item(
            "shareEdit",
            Page::Window,
            n_("共有モード"),
            n_("共有中の編集"),
            Kind::Select {
                options: &[("lock", n_("閲覧専用にする")), ("body", n_("本文だけ編集できる"))],
                def: "lock",
            },
        ),
        n_("「本文だけ編集できる」にすると、共有中も本文を書き換えられます（会議中の議事録・その場の修正向け）。\nタイトル・タグは変えられず、パスワードなどの伏せ字はカーソルを置いても外れません。\n閲覧専用にしてあったタブは、閲覧専用のままです"),
    ),
    // 情報（版の表示は settings.rs が項目の後に描く）
    tipped(
        item(
            "updateDir",
            Page::Info,
            n_("更新"),
            n_("更新の確認先"),
            Kind::Line {
                placeholder: r"\\server\share\Jade",
            },
        ),
        n_("リリースを置いている共有フォルダです。起動したときに、新しい版があれば知らせます。\n空なら確認しません"),
    ),
];

/// フォントの系統（PC に無い文字を描くフォントの並び。themes.css の --font-gothic・--font-mincho・--font-monospace）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FontBase {
    Gothic,
    Mincho,
    Mono,
}

impl FontBase {
    fn names(self) -> &'static [&'static str] {
        match self {
            FontBase::Gothic => &crate::themes_gen::FONT_UI,
            FontBase::Mincho => &["Yu Mincho", "YuMincho", "BIZ UDPMincho", "MS PMincho"],
            // 日本語の文字の無い等幅のフォントは、BIZ UDゴシックで日本語を描く（Electron 版の JA_MONO）
            FontBase::Mono => &crate::themes_gen::FONT_MONO,
        }
    }
}

/// フォントの選択肢 1 つ（Electron 版の prefs.js の FONT_GROUPS の 1 行。キーは設定に残るので変えない）
pub struct FontChoice {
    pub key: &'static str,
    pub label: &'static str,
    /// フォント名（別名があれば並べる）。空なら系統の並びそのもの（基本の 3 つ）
    pub names: &'static [&'static str],
    pub base: FontBase,
}

const fn f(
    key: &'static str,
    label: &'static str,
    names: &'static [&'static str],
    base: FontBase,
) -> FontChoice {
    FontChoice {
        key,
        label,
        names,
        base,
    }
}

use FontBase::{Gothic as G, Mincho as M, Mono as O};

/// フォントの選択肢（見出し, 選択肢）。Electron 版の FONT_GROUPS と同じ並び
pub const FONT_GROUPS: &[(&str, &[FontChoice])] = &[
    (
        n_("基本"),
        &[
            f("gothic", n_("ゴシック体"), &[], G),
            f("mincho", n_("明朝体"), &[], M),
            f("mono", n_("等幅"), &[], O),
        ],
    ),
    (
        n_("ゴシック"),
        &[
            f("yu-gothic-ui", n_("游ゴシック UI"), &["Yu Gothic UI"], G),
            f("yu-gothic", n_("游ゴシック"), &["Yu Gothic"], G),
            f("meiryo", n_("メイリオ"), &["Meiryo"], G),
            f("meiryo-ui", "Meiryo UI", &["Meiryo UI"], G),
            f("ms-pgothic", n_("ＭＳ Ｐゴシック"), &["MS PGothic"], G),
            f("noto-sans", "Noto Sans JP", &["Noto Sans JP"], G),
            f("biz-pgothic", n_("BIZ UDPゴシック"), &["BIZ UDPGothic"], G),
            f("biz-gothic", n_("BIZ UDゴシック"), &["BIZ UDGothic"], G),
            f("mplus-1p", "M PLUS 1p", &["M PLUS 1p"], G),
            f(
                "source-han-sans",
                n_("源ノ角ゴシック"),
                &["Source Han Sans JP", "Source Han Sans", "Noto Sans CJK JP"],
                G,
            ),
            f(
                "zen-kaku",
                "Zen Kaku Gothic New",
                &["Zen Kaku Gothic New"],
                G,
            ),
        ],
    ),
    (
        n_("明朝"),
        &[
            f("yu-mincho", n_("游明朝"), &["Yu Mincho"], M),
            f("ms-pmincho", n_("ＭＳ Ｐ明朝"), &["MS PMincho"], M),
            f("noto-serif", "Noto Serif JP", &["Noto Serif JP"], M),
            f(
                "biz-mincho",
                n_("BIZ UDP明朝"),
                &["BIZ UDPMincho", "BIZ UDPMincho Medium"],
                M,
            ),
            f(
                "source-han-serif",
                n_("源ノ明朝"),
                &[
                    "Source Han Serif JP",
                    "Source Han Serif",
                    "Noto Serif CJK JP",
                ],
                M,
            ),
            f("zen-old-mincho", "Zen Old Mincho", &["Zen Old Mincho"], M),
        ],
    ),
    (
        n_("欧文（日本語はゴシック体）"),
        &[
            f("segoe-ui", "Segoe UI", &["Segoe UI"], G),
            f("arial", "Arial", &["Arial"], G),
            f("verdana", "Verdana", &["Verdana"], G),
            f("tahoma", "Tahoma", &["Tahoma"], G),
            f("calibri", "Calibri", &["Calibri"], G),
            f("inter", "Inter", &["Inter"], G),
            f("georgia", "Georgia", &["Georgia"], M),
            f("times", "Times New Roman", &["Times New Roman"], M),
        ],
    ),
    (
        n_("等幅（日本語を含まないものは BIZ UDゴシック）"),
        &[
            f("cascadia-code", "Cascadia Code", &["Cascadia Code"], O),
            f("cascadia", "Cascadia Mono", &["Cascadia Mono"], O),
            f("consolas", "Consolas", &["Consolas"], O),
            f("0xproto", "0xProto", &["0xProto"], O),
            f("jetbrains", "JetBrains Mono", &["JetBrains Mono"], O),
            f("fira-code", "Fira Code", &["Fira Code"], O),
            f("source-code", "Source Code Pro", &["Source Code Pro"], O),
            f("hackgen", "HackGen", &["HackGen"], O),
            f("plemol", "PlemolJP", &["PlemolJP"], O),
            f("udev", "UDEV Gothic", &["UDEV Gothic"], O),
            f("firge", "Firge", &["Firge"], O),
            f("ms-gothic", n_("ＭＳ ゴシック"), &["MS Gothic"], O),
        ],
    ),
];

/// キーのフォント（無い・空のキーは None）
pub fn font_choice(key: &str) -> Option<&'static FontChoice> {
    FONT_GROUPS
        .iter()
        .flat_map(|(_, list)| list.iter())
        .find(|c| c.key == key)
}

/// 画面・本文のフォントの並び（Electron 版の fontFamily）。英字のフォントを選んでいれば、その名前を先に並べる
/// （英字を持たない文字＝日本語は、後ろのフォントで描かれる）。どちらも選んでいなければテーマの既定（ゴシック体）
pub fn font_stack(main: &str, latin: &str) -> Vec<&'static str> {
    let main = font_choice(main);
    let mut out: Vec<&'static str> = Vec::new();
    // 英字のフォントは、そのフォント自身の名前だけ（基本の 3 つは、その系統の並び）
    if let Some(l) = font_choice(latin) {
        out.extend(if l.names.is_empty() {
            l.base.names()
        } else {
            l.names
        });
    }
    match main {
        Some(m) => {
            out.extend(m.names);
            out.extend(m.base.names());
        }
        // 選んでいなければ、テーマの字体（帳面は BIZ UDPGothic）を頭に置いたゴシックの並び
        None => {
            out.extend(crate::theme::current().fonts);
            out.extend(FontBase::Gothic.names());
        }
    }
    let mut seen = std::collections::HashSet::new();
    out.retain(|n| seen.insert(*n));
    out
}

/// そのページの項目
pub fn items_of(page: Page) -> impl Iterator<Item = &'static Item> {
    ITEMS.iter().filter(move |it| it.page == page)
}

/// 数を範囲に収め、刻みに合わせる（− ＋ で変えたとき）
pub fn step_number(v: f64, delta: f64, min: f64, max: f64, step: f64) -> f64 {
    let n = ((v + delta) / step).round() * step;
    // 0.05 刻みなどで出る誤差（1.8500000000000001）を消す
    ((n * 100.0).round() / 100.0).clamp(min, max)
}

/// 数の欄に打った文字を、設定に入れる値にする。空・数でなければ None。
/// `clamp` なら範囲の外は端の値にする（Enter。Electron 版と同じ）。そうでなければ範囲の外は None（打っている途中）
pub fn parse_number(text: &str, min: f64, max: f64, clamp: bool) -> Option<f64> {
    // 全角の数字・小数点・マイナスも受ける（日本語入力のまま打っても入るように）
    let ascii: String = text
        .trim()
        .chars()
        .map(|c| match c {
            '０'..='９' => char::from(b'0' + (c as u32 - '０' as u32) as u8),
            '．' => '.',
            '－' | '−' => '-',
            c => c,
        })
        .collect();
    let v: f64 = ascii.parse().ok().filter(|v: &f64| v.is_finite())?;
    if clamp {
        Some(v.clamp(min, max))
    } else {
        (min..=max).contains(&v).then_some(v)
    }
}

/// 範囲の下端から数えて刻みに合わせ、範囲に収める（Electron 版の input[type=range] の値の決め方）
fn snap(v: f64, (min, max, step): (f64, f64, f64)) -> f64 {
    let n = min + ((v - min) / step).round() * step;
    // 0.05 刻みなどで出る誤差（1.8500000000000001）を消す（刻みはどれも小数 2 桁まで）
    ((n * 100.0).round() / 100.0).clamp(min, max)
}

/// 値の、範囲の中の割合（0〜1）。スライダーの線を塗る長さと、つまみの位置（Electron 版の fillRange の --pct）
pub fn slider_ratio(v: f64, min: f64, max: f64) -> f32 {
    if max <= min {
        return 0.0;
    }
    ((v - min) / (max - min)).clamp(0.0, 1.0) as f32
}

/// スライダーを押した・ドラッグした位置の値。`x` は線の左端からの距離、`width` は線の長さ、`thumb` はつまみの幅。
/// つまみの中心が指の下に来る値にする（つまみの中心が動ける幅は、線の長さからつまみの幅を引いた分）
pub fn slider_value_at(x: f32, width: f32, thumb: f32, range: (f64, f64, f64)) -> f64 {
    let (min, max, _) = range;
    let room = width - thumb;
    let ratio = if room > 0.0 {
        ((x - thumb / 2.0) / room).clamp(0.0, 1.0)
    } else {
        0.0
    };
    snap(min + f64::from(ratio) * (max - min), range)
}

/// スライダーのキーで動かした値（Chromium の input[type=range] と同じ）。
/// ← ↓ は 1 刻み減らし、→ ↑ は増やす。PageDown・PageUp は範囲の 1/10（刻みより小さければ 1 刻み）、Home・End は端。
/// ほかのキーは None
pub fn slider_key(v: f64, key: &str, range: (f64, f64, f64)) -> Option<f64> {
    let (min, max, step) = range;
    let big = step.max((max - min) / 10.0);
    let n = match key {
        "left" | "down" => v - step,
        "right" | "up" => v + step,
        "pagedown" => v - big,
        "pageup" => v + big,
        "home" => min,
        "end" => max,
        _ => return None,
    };
    Some(snap(n, range))
}

/// 数の表示（整数なら小数点を付けない）
pub fn number_text(v: f64) -> String {
    if v.fract() == 0.0 {
        format!("{v:.0}")
    } else {
        format!("{v}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_unique_and_pages_known() {
        let mut keys: Vec<_> = ITEMS.iter().map(|it| it.key).collect();
        keys.sort();
        keys.dedup();
        assert_eq!(keys.len(), ITEMS.len());
        // 同じページの同じ見出しは続けて並ぶ（見出しを 1 回だけ出す）
        for p in Page::ALL {
            let groups: Vec<_> = items_of(p).map(|it| it.group).collect();
            let mut seen = Vec::new();
            for g in groups {
                if seen.last() != Some(&g) {
                    assert!(!seen.contains(&g), "{g} が飛び飛び");
                    seen.push(g);
                }
            }
        }
    }

    #[test]
    fn hotkey_options_match_candidates() {
        let it = ITEMS.iter().find(|it| it.key == "hotkey").unwrap();
        let Kind::Select { options, def } = &it.kind else {
            panic!("hotkey は選ぶ項目");
        };
        let values: Vec<_> = options.iter().map(|(v, _)| *v).collect();
        let mut want = crate::prefs::HOTKEYS.to_vec();
        want.push("");
        assert_eq!(values, want);
        assert_eq!(*def, crate::prefs::DEFAULT_HOTKEY);
    }

    #[test]
    fn capture_hotkey_options_match_candidates() {
        let it = ITEMS.iter().find(|it| it.key == "captureHotkey").unwrap();
        let Kind::Select { options, def } = &it.kind else {
            panic!("captureHotkey は選ぶ項目");
        };
        let values: Vec<_> = options.iter().map(|(v, _)| *v).collect();
        let mut want = crate::prefs::CAPTURE_HOTKEYS.to_vec();
        want.push("");
        assert_eq!(values, want);
        assert_eq!(*def, crate::prefs::DEFAULT_CAPTURE_HOTKEY);
    }

    /// フォントの並びは Electron 版の fontFamily と同じ: 英字のフォント → 日本語のフォント → その系統の並び
    #[test]
    fn font_stack_like_electron() {
        // どちらも選んでいなければテーマの既定（ゴシック体）
        assert_eq!(font_stack("", ""), crate::themes_gen::FONT_UI.to_vec());
        let s = font_stack("yu-mincho", "");
        assert_eq!(s[0], "Yu Mincho");
        assert!(s.contains(&"MS PMincho"));
        // 英字のフォントを先に並べ、日本語のフォントで残りの文字を描く
        let s = font_stack("meiryo", "consolas");
        assert_eq!(&s[..2], ["Consolas", "Meiryo"]);
        // 英字だけ選べば、日本語はテーマの既定
        assert_eq!(font_stack("", "segoe-ui")[0], "Segoe UI");
        assert!(font_stack("", "segoe-ui").contains(&"Yu Gothic UI"));
        // 知らないキー（消したフォントなど）は選んでいないのと同じ
        assert_eq!(font_stack("知らない", ""), font_stack("", ""));
        // キーは重ならない
        let mut keys: Vec<_> = FONT_GROUPS
            .iter()
            .flat_map(|(_, l)| l.iter().map(|c| c.key))
            .collect();
        let n = keys.len();
        keys.sort();
        keys.dedup();
        assert_eq!(keys.len(), n);
    }

    #[test]
    fn 共有中の編集は_electron_版と同じ選択肢で既定は閲覧専用() {
        let it = ITEMS.iter().find(|it| it.key == "shareEdit").unwrap();
        assert_eq!(
            (it.page, it.group, it.label),
            (Page::Window, "共有モード", "共有中の編集")
        );
        let Kind::Select { options, def } = &it.kind else {
            panic!("shareEdit は選ぶ項目");
        };
        assert_eq!(
            *options,
            &[("lock", "閲覧専用にする"), ("body", "本文だけ編集できる")]
        );
        assert_eq!(*def, "lock");
    }

    #[test]
    fn numbers() {
        assert_eq!(step_number(1.5, 0.5, 0.5, 10.0, 0.5), 2.0);
        assert_eq!(step_number(0.5, -0.5, 0.5, 10.0, 0.5), 0.5);
        assert_eq!(step_number(10.0, 0.5, 0.5, 10.0, 0.5), 10.0);
        // 刻みに合わない値（手で書いた 1.3）は刻みに合わせる
        assert_eq!(step_number(1.3, 0.5, 0.5, 10.0, 0.5), 2.0);
        assert_eq!(number_text(2.0), "2");
        assert_eq!(number_text(1.5), "1.5");
        assert_eq!(number_text(step_number(1.8, 0.05, 1.2, 2.6, 0.05)), "1.85");
        // 数の欄に打った値: 打っている途中は範囲の中だけ、Enter では端の値にそろえる
        assert_eq!(parse_number("18", 12.0, 22.0, false), Some(18.0));
        assert_eq!(parse_number("1", 12.0, 22.0, false), None);
        assert_eq!(parse_number("1", 12.0, 22.0, true), Some(12.0));
        assert_eq!(parse_number("99", 12.0, 22.0, true), Some(22.0));
        assert_eq!(parse_number(" １．５ ", 0.5, 10.0, false), Some(1.5));
        assert_eq!(parse_number("", 0.5, 10.0, true), None);
        assert_eq!(parse_number("abc", 0.5, 10.0, true), None);
    }

    /// スライダーの付く項目は、Electron 版の index.html の input[type=range] の 5 つ（自動保存の間隔は数の欄だけ）
    #[test]
    fn sliders_are_the_size_items() {
        let sliders: Vec<_> = ITEMS
            .iter()
            .filter(|it| matches!(it.kind, Kind::Number { slider: true, .. }))
            .map(|it| it.key)
            .collect();
        assert_eq!(
            sliders,
            ["uiSize", "docSize", "titleSize", "lineHeight", "pageWidth"]
        );
    }

    #[test]
    fn slider_position_to_value() {
        let line_height = (1.2, 2.6, 0.05);
        // 線 216px・つまみ 16px: つまみの中心が動けるのは 8px〜208px
        assert_eq!(slider_value_at(8.0, 216.0, 16.0, line_height), 1.2);
        assert_eq!(slider_value_at(208.0, 216.0, 16.0, line_height), 2.6);
        assert_eq!(slider_value_at(108.0, 216.0, 16.0, line_height), 1.9);
        // 線の外（ドラッグで線の外まで出た）は端の値
        assert_eq!(slider_value_at(-40.0, 216.0, 16.0, line_height), 1.2);
        assert_eq!(slider_value_at(900.0, 216.0, 16.0, line_height), 2.6);
        // 刻みは範囲の下端から数える（本文の幅は 600 から 20 刻み）
        let width = (600.0, 1600.0, 20.0);
        assert_eq!(slider_value_at(9.0, 216.0, 16.0, width), 600.0);
        assert_eq!(slider_value_at(12.0, 216.0, 16.0, width), 620.0);
        assert_eq!(slider_ratio(1.9, 1.2, 2.6), 0.5);
        assert_eq!(slider_ratio(9.0, 12.0, 22.0), 0.0);
    }

    #[test]
    fn slider_keys() {
        let doc = (12.0, 22.0, 1.0);
        assert_eq!(slider_key(16.0, "right", doc), Some(17.0));
        assert_eq!(slider_key(16.0, "up", doc), Some(17.0));
        assert_eq!(slider_key(16.0, "left", doc), Some(15.0));
        assert_eq!(slider_key(16.0, "down", doc), Some(15.0));
        assert_eq!(slider_key(16.0, "home", doc), Some(12.0));
        assert_eq!(slider_key(16.0, "end", doc), Some(22.0));
        assert_eq!(slider_key(22.0, "right", doc), Some(22.0));
        assert_eq!(slider_key(16.0, "pageup", doc), Some(17.0));
        let width = (600.0, 1600.0, 20.0);
        assert_eq!(slider_key(600.0, "pageup", width), Some(700.0));
        assert_eq!(slider_key(1.8, "right", (1.2, 2.6, 0.05)), Some(1.85));
        assert_eq!(slider_key(16.0, "a", doc), None);
    }
}
