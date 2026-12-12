//! 生成: tools/gen-themes.mjs（出典: Electron 版の themelist.js の SHAPES と、shapes.css・themes.css の形の変数）。手で書き換えない

#![allow(dead_code)]

/// 選択中のタブの示し方（look.tab・tabBorder）
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TabLook {
    /// 線で囲んだ小さな箱（窓枠）
    Outline,
    /// 強調色のベタ塗り（ブロック）
    Fill,
    /// 罫の箱を並べ、選択中は紙の色（帳面）
    Ledger,
}

/// 欄の見出しの形（look.head）
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Head {
    /// 枠の線の上に名前
    Line,
    /// 端を斜めに切った札
    Cut,
    /// 縦書きの帯
    Band,
    /// 文字だけ
    Plain,
}

/// 形 1 つ
pub struct ShapeDef {
    /// 設定ファイルの shape と同じ
    pub key: &'static str,
    pub name: &'static str,
    pub desc: &'static str,
    /// --radius（ボタン・入力欄・一覧の行）
    pub radius: f32,
    /// --radius-lg（浮く物・ダイアログ）
    pub radius_lg: f32,
    /// --radius-chip（タグ・ステータスの札。標準テーマの既定は丸薬形）
    pub radius_chip: f32,
    /// 選択中のメモを強調色で塗る（look.selBg が accent。でなければテーマの選択の色）
    pub sel_accent: bool,
    /// 選択中のメモを太字にする（look.sel の太さが 700）
    pub sel_bold: bool,
    pub tab: TabLook,
    /// 編集欄を線の枠で囲む（look.frame が line）
    pub pane_frame: bool,
    pub head: Head,
    /// 状態の印を 1 文字の角印にする（look.mark が seal）
    pub seal: bool,
    /// 浮く物の影がぼかさない影（look.shadow が hard）
    pub hard_shadow: bool,
}

pub const SHAPES: [ShapeDef; 3] = [
    ShapeDef {
        key: "frame",
        name: crate::i18n::n_("窓枠"),
        desc: crate::i18n::n_(
            "欄と浮いて出る物を、1px の枠の線の上に名前を乗せた箱にします。操作している枠だけ、線が強調色になります",
        ),
        radius: 4.0,
        radius_lg: 4.0,
        radius_chip: 4.0,
        sel_accent: false,
        sel_bold: false,
        tab: TabLook::Outline,
        pane_frame: true,
        head: Head::Line,
        seal: false,
        hard_shadow: false,
    },
    ShapeDef {
        key: "block",
        name: crate::i18n::n_("ブロック"),
        desc: crate::i18n::n_(
            "線を引かず、塗った面と、端を斜めに切った札で区切ります。選択中は強調色で塗ります",
        ),
        radius: 0.0,
        radius_lg: 0.0,
        radius_chip: 0.0,
        sel_accent: true,
        sel_bold: true,
        tab: TabLook::Fill,
        pane_frame: false,
        head: Head::Cut,
        seal: false,
        hard_shadow: false,
    },
    ShapeDef {
        key: "ledger",
        name: crate::i18n::n_("帳面"),
        desc: crate::i18n::n_("Ledger は帳面の形で固定です"),
        radius: 0.0,
        radius_lg: 0.0,
        radius_chip: 0.0,
        sel_accent: false,
        sel_bold: false,
        tab: TabLook::Ledger,
        pane_frame: false,
        head: Head::Band,
        seal: true,
        hard_shadow: true,
    },
];

/// 標準テーマで選べる形（設定画面の並び）
pub const STANDARD_SHAPES: [&str; 2] = ["frame", "block"];

/// 既定の形（設定に shape が無い・知らない値のとき）
pub const DEFAULT_SHAPE: &str = "frame";

/// 形を決めているテーマ（テーマ, 形）。このテーマの間は、選んだ形によらずこの形
pub const FIXED_SHAPES: [(&str, &str); 1] = [("ledger", "ledger")];

/// ブロックの斜めの切り口の幅（--cut）
pub const CUT: f32 = 10.0;

/// 式の元にする文字の段（--fs-xs・--fs-ui）
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fs {
    Xs,
    Ui,
}

/// 文字の段から決まる寸法: max(min, 段 × k + add)（px）
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct FsCalc {
    pub base: Fs,
    pub k: f32,
    pub add: f32,
    pub min: f32,
}

/// 画面の小さい文字（件数・補足・欄の見出し。--fs-xs）
pub const FS_XS: FsCalc = FsCalc {
    base: Fs::Ui,
    k: 1.0,
    add: -2.0,
    min: 12.0,
};

/// 画面のやや小さい文字（--fs-sm）
pub const FS_SM: FsCalc = FsCalc {
    base: Fs::Ui,
    k: 1.0,
    add: -1.0,
    min: 12.0,
};

/// ツリー・お気に入りの行の最小の高さ
pub const TREE_ROW_H: f32 = 30.0;

/// ツリーの 1 段の字下げ
pub const TREE_INDENT: f32 = 16.0;

/// タグ・ステータスの欄の行の最小の高さ
pub const TAG_ROW_H: f32 = 26.0;

/// ステータスの欄の 1 行の高さ（文字の段からの式）
pub const STATUS_ROW_H: FsCalc = FsCalc {
    base: Fs::Ui,
    k: 1.6,
    add: 4.0,
    min: 26.0,
};

/// 札（タグ・ステータス・「+ タグ」）の上下の余白
pub const CHIP_PAD_Y: f32 = 1.0;

/// 札の左右の余白
pub const CHIP_PAD_X: f32 = 8.0;

/// 札の中の、印と文字のすき間
pub const CHIP_GAP: f32 = 4.0;

/// ステータスの札の左の余白（印の分だけ詰める）
pub const STATUS_CHIP_PAD_LEFT: f32 = 6.0;

/// 窓枠: 箱の上の余白（欄の間）
pub const FRAME_BOX_MARGIN_Y: f32 = 14.0;

/// 窓枠: 箱の左右の余白
pub const FRAME_BOX_MARGIN_X: f32 = 8.0;

/// 窓枠: 箱の角丸
pub const FRAME_BOX_RADIUS: f32 = 4.0;

/// 窓枠: 箱の中身の上下の余白
pub const FRAME_BOX_PAD_Y: f32 = 4.0;

/// 窓枠: 箱の見出しの行の高さ（線は行の真ん中）
pub const FRAME_HEAD_H: FsCalc = FsCalc {
    base: Fs::Xs,
    k: 1.6,
    add: 2.0,
    min: 0.0,
};

/// 窓枠: 見出しの行の左右の余白（線の角から名前まで）
pub const FRAME_HEAD_PAD_X: f32 = 8.0;

/// 窓枠: 線を切る名前・件数の左右の余白
pub const FRAME_LABEL_PAD_X: f32 = 3.0;

/// 窓枠: 線を切る件数の左右の余白
pub const FRAME_COUNT_PAD_X: f32 = 5.0;

/// ブロック: 欄の見出しの札の高さ
pub const BLOCK_HEAD_H: f32 = 24.0;

/// ブロック: 欄の見出しの上の余白
pub const BLOCK_HEAD_MARGIN_TOP: f32 = 10.0;

/// ブロック: 欄の見出しの下の余白
pub const BLOCK_HEAD_MARGIN_BOTTOM: f32 = 4.0;

/// 窓枠: 文字数の帯の高さ（--st-h。編集欄の枠の下の線に乗せる）
pub const STATUS_BAR_H: FsCalc = FsCalc {
    base: Fs::Xs,
    k: 1.6,
    add: 6.0,
    min: 0.0,
};
