//! 生成: tools/gen-titlebar.mjs（出典: Electron 版の style.css・shapes.css・themes.css のタイトルバーの規則と、jade.svg）。手で書き換えない

/// 左右の列の最小の幅（grid-template-columns。中央の欄を窓の真ん中に置く）
#[allow(dead_code)] // アプリバーを無くした形では使わない（出典の表として残す）
pub const SIDE_MIN: f32 = 180.0;
/// 中央の欄（パンくず）の最大の幅
pub const CENTER_MAX: f32 = 560.0;
/// アプリ名の左右の余白（.tb-brand）
#[allow(dead_code)] // アプリバーを無くした形では使わない（出典の表として残す）
pub const BRAND_PAD_X: f32 = 14.0;
/// ロゴの大きさと、右のすき間
#[allow(dead_code)] // アプリバーを無くした形では使わない（出典の表として残す）
pub const LOGO: f32 = 18.0;
#[allow(dead_code)] // アプリバーを無くした形では使わない（出典の表として残す）
pub const LOGO_GAP: f32 = 8.0;
/// アプリ名の太さ
#[allow(dead_code)] // アプリバーを無くした形では使わない（出典の表として残す）
pub const TITLE_WEIGHT: f32 = 600.0;
/// パンくずの高さ・左右の余白・中のすき間・キーの説明の左のすき間
pub const CRUMB_H: f32 = 26.0;
#[allow(dead_code)] // アプリバーを無くした形では使わない（出典の表として残す）
pub const CRUMB_PAD_X: f32 = 10.0;
pub const CRUMB_GAP: f32 = 4.0;
pub const KBD_GAP: f32 = 6.0;
/// 右の列のボタンのすき間と、窓の操作ボタンの左のすき間
#[allow(dead_code)] // アプリバーを無くした形では使わない（出典の表として残す）
pub const ACTIONS_GAP: f32 = 2.0;
#[allow(dead_code)] // アプリバーを無くした形では使わない（出典の表として残す）
pub const CONTROLS_GAP: f32 = 4.0;
/// 右の列の絵のボタン（.tb-actions .iconbtn）の上下・左右の余白
#[allow(dead_code)] // アプリバーを無くした形では使わない（出典の表として残す）
pub const ICON_BTN_PAD_Y: f32 = 4.0;
#[allow(dead_code)] // アプリバーを無くした形では使わない（出典の表として残す）
pub const ICON_BTN_PAD_X: f32 = 6.0;
/// 窓の操作ボタンの幅と、絵の上の余白（絵は 24px の枠）
pub const WIN_BTN_W: f32 = 46.0;
pub const WIN_ICON_TOP: f32 = 6.0;
/// 閉じるボタンに乗ったときの地と絵の色（Windows 11 と同じ。テーマによらない）
pub const CLOSE_HOVER_BG: u32 = 0xe81123ff;
pub const CLOSE_HOVER_TEXT: u32 = 0xffffffff;
/// --fs-sm・--fs-xs: max(最小, 画面の文字サイズ − 差)
#[allow(dead_code)] // アプリバーを無くした形では使わない（出典の表として残す）
pub const FS_SM: (f32, f32) = (12.0, 1.0);
#[allow(dead_code)] // アプリバーを無くした形では使わない（出典の表として残す）
pub const FS_XS: (f32, f32) = (12.0, 2.0);

/// 帯の下の区切り（標準の 1px の線は、どの形も使わない）
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Rule {
    /// なし
    None,
    /// 子持ち罫（太い罫・すき間・細い罫 1px）
    Double,
}

/// アプリ名の出し方
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Brand {
    /// ロゴと名前
    Logo,
    /// 強調色の札（大文字・端を斜めに切る）
    Label,
    /// 二重の枠の題箋
    Ledger,
}

/// パンくずの面
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Crumb {
    /// 入力欄の地（--input-bg）と 1px の線（--line）
    Input,
    /// 地は透明で、線（--fr-rest）だけ
    Outline,
    /// 面の地（--blk）。線なし
    Block,
}

/// 形ごとの違い（SHAPES の形ごとに 1 つ）
pub struct Look {
    pub shape: &'static str,
    pub height: f32,
    #[allow(dead_code)]
    pub rule: Rule,
    #[allow(dead_code)]
    pub brand: Brand,
    pub crumb: Crumb,
}

pub const LOOKS: [Look; 3] = [
    Look {
        shape: "frame",
        height: 42.0,
        rule: Rule::None,
        brand: Brand::Logo,
        crumb: Crumb::Outline,
    },
    Look {
        shape: "block",
        height: 36.0,
        rule: Rule::None,
        brand: Brand::Label,
        crumb: Crumb::Block,
    },
    Look {
        shape: "ledger",
        height: 41.0,
        rule: Rule::Double,
        brand: Brand::Ledger,
        crumb: Crumb::Input,
    },
];

/// ブロック: アプリ名の札（.tb-brand の左の余白・札の左右の余白・太さ・書体）
#[allow(dead_code)] // アプリバーを無くした形では使わない（出典の表として残す）
pub const BLOCK_BRAND_PAD_L: f32 = 0.0;
#[allow(dead_code)] // アプリバーを無くした形では使わない（出典の表として残す）
pub const BLOCK_TITLE_PAD_L: f32 = 14.0;
#[allow(dead_code)] // アプリバーを無くした形では使わない（出典の表として残す）
pub const BLOCK_TITLE_PAD_R: f32 = 10.0;
pub const BLOCK_TITLE_WEIGHT: f32 = 700.0;
pub const BLOCK_TITLE_FONT: &str = "BIZ UDGothic";
/// Ledger: 太い罫の太さとすき間（合わせて帯の下の余白）・題箋の左の余白・高さ・左右の余白・外の枠までの間・太さ
#[allow(dead_code)] // アプリバーを無くした形では使わない（出典の表として残す）
pub const LEDGER_RULE_THICK: f32 = 3.0;
#[allow(dead_code)] // アプリバーを無くした形では使わない（出典の表として残す）
pub const LEDGER_RULE_GAP: f32 = 2.0;
#[allow(dead_code)] // アプリバーを無くした形では使わない（出典の表として残す）
pub const LEDGER_BRAND_PAD_L: f32 = 12.0;
#[allow(dead_code)] // アプリバーを無くした形では使わない（出典の表として残す）
pub const LEDGER_TITLE_H: f32 = 22.0;
#[allow(dead_code)] // アプリバーを無くした形では使わない（出典の表として残す）
pub const LEDGER_TITLE_PAD_X: f32 = 12.0;
#[allow(dead_code)] // アプリバーを無くした形では使わない（出典の表として残す）
pub const LEDGER_OUTLINE_OFFSET: f32 = 2.0;
#[allow(dead_code)] // アプリバーを無くした形では使わない（出典の表として残す）
pub const LEDGER_TITLE_WEIGHT: f32 = 700.0;

/// 左端の細い列（#rail）の幅・上下の余白・ボタンの余白・絵の大きさ
#[allow(dead_code)] // アプリバーを無くした形では使わない（出典の表として残す）
pub const RAIL_W: f32 = 44.0;
#[allow(dead_code)] // アプリバーを無くした形では使わない（出典の表として残す）
pub const RAIL_PAD_TOP: f32 = 2.0;
#[allow(dead_code)] // アプリバーを無くした形では使わない（出典の表として残す）
pub const RAIL_PAD_BOTTOM: f32 = 8.0;
#[allow(dead_code)] // アプリバーを無くした形では使わない（出典の表として残す）
pub const RAIL_BTN_PAD: f32 = 6.0;
#[allow(dead_code)] // アプリバーを無くした形では使わない（出典の表として残す）
pub const RAIL_ICON: f32 = 20.0;
/// Ledger の綴じ代: ボタンの余白・縦の糸の位置・穴の縦の位置（帯の高さから穴の高さを引いた分の割合）・穴の絵の寸法
#[allow(dead_code)] // アプリバーを無くした形では使わない（出典の表として残す）
pub const LEDGER_RAIL_BTN_PAD: f32 = 5.0;
#[allow(dead_code)] // アプリバーを無くした形では使わない（出典の表として残す）
pub const LEDGER_THREAD_X: f32 = 8.0;
#[allow(dead_code)] // アプリバーを無くした形では使わない（出典の表として残す）
pub const LEDGER_HOLE_AT: [f32; 4] = [0.22, 0.41, 0.59, 0.78];
#[allow(dead_code)] // アプリバーを無くした形では使わない（出典の表として残す）
pub const LEDGER_HOLE_W: f32 = 12.0;
#[allow(dead_code)] // アプリバーを無くした形では使わない（出典の表として残す）
pub const LEDGER_HOLE_H: f32 = 7.0;
#[allow(dead_code)] // アプリバーを無くした形では使わない（出典の表として残す）
pub const LEDGER_HOLE_THREAD_Y: f32 = 3.0;
#[allow(dead_code)] // アプリバーを無くした形では使わない（出典の表として残す）
pub const LEDGER_HOLE_THREAD_LEN: f32 = 5.0;
#[allow(dead_code)] // アプリバーを無くした形では使わない（出典の表として残す）
pub const LEDGER_HOLE_BOX_X: f32 = 5.0;
#[allow(dead_code)] // アプリバーを無くした形では使わない（出典の表として残す）
pub const LEDGER_HOLE_BOX: f32 = 7.0;

/// パレット: 入力欄の左右の余白
pub const CMD_INPUT_PAD_X: f32 = 10.0;
/// パレット: 結果の箱の入力欄からの間・内の余白・最大の高さ（窓の高さの割合と px の小さい方）
pub const CMD_LIST_GAP: f32 = 4.0;
pub const CMD_LIST_PAD: f32 = 4.0;
pub const CMD_LIST_MAX_VH: f32 = 0.6;
pub const CMD_LIST_MAX_H: f32 = 440.0;
/// パレット: 候補の行のすき間・上下と左右の余白・選択中の地（強調色の %）・アイコンの大きさ
pub const CMD_ROW_GAP: f32 = 8.0;
pub const CMD_ROW_PAD_Y: f32 = 4.0;
pub const CMD_ROW_PAD_X: f32 = 10.0;
pub const CMD_ON_TINT: f32 = 14.0;
pub const CMD_ICON: f32 = 14.0;
/// パレット: 見出しの階層（H1〜H6）の幅・階層ごとの字下げ・キーの左のすき間・キーの書体・案内の行の上の間
pub const CMD_LV_W: f32 = 22.0;
pub const CMD_HEAD_INDENT: f32 = 12.0;
pub const CMD_KBD_GAP: f32 = 12.0;
pub const CMD_KBD_FONT: &str = "Segoe UI";
pub const CMD_HINT_TOP: f32 = 4.0;
/// 窓枠のパレット: 開いている間の入力欄の下げ幅・結果の箱の間（すき間はタイトルバーの色）・結果の箱の上の余白・線の上の名前の位置と余白と高さ
pub const FRAME_CMD_DROP: f32 = 4.0;
pub const FRAME_CMD_LIST_GAP: f32 = 14.0;
pub const FRAME_CMD_LIST_PAD_TOP: f32 = 10.0;
pub const FRAME_CMD_LABEL_LEFT: f32 = 10.0;
pub const FRAME_CMD_LABEL_PAD_X: f32 = 5.0;
pub const FRAME_CMD_LABEL_H: f32 = 16.0;
/// ブロックのパレット: 入力欄の左の強調色の帯・候補の行の余白・探し方の札の右の余白と切り口の右の余白・入力欄の右の余白（fs_xs の倍数と足す px）・札の色の割合（%）
pub const BLOCK_CMD_BAR: f32 = 3.0;
pub const BLOCK_CMD_ROW_PAD_Y: f32 = 5.0;
pub const BLOCK_CMD_ROW_PAD_X: f32 = 12.0;
pub const BLOCK_CMD_KIND_PAD_R: f32 = 10.0;
pub const BLOCK_CMD_KIND_PAD_CUT: f32 = 6.0;
pub const BLOCK_CMD_INPUT_FS: f32 = 10.2;
pub const BLOCK_CMD_INPUT_EXTRA: f32 = 22.0;
pub const BLOCK_CMD_KIND_MIX: f32 = 70.0;

/// お知らせ（#toast）: 下からの位置・重ねる間・最大の幅（px と窓の幅の割合の小さい方）・上下と左右の余白・中のすき間
pub const TOAST_BOTTOM: f32 = 20.0;
pub const TOAST_STACK_GAP: f32 = 8.0;
pub const TOAST_MAX_W: f32 = 640.0;
pub const TOAST_MAX_VW: f32 = 0.9;
pub const TOAST_PAD_Y: f32 = 8.0;
pub const TOAST_PAD_X: f32 = 16.0;
pub const TOAST_GAP: f32 = 10.0;
/// お知らせのボタン（元に戻す）の余白と、閉じるボタンを右へ寄せる幅
pub const TOAST_ACTION_PAD_Y: f32 = 2.0;
pub const TOAST_ACTION_PAD_X: f32 = 10.0;
pub const TOAST_CLOSE_PULL: f32 = 8.0;
/// 絵だけのボタン（.iconbtn。お知らせの閉じる）の上下・左右の余白
pub const ICONBTN_PAD_Y: f32 = 5.0;
pub const ICONBTN_PAD_X: f32 = 7.0;

/// アプリのロゴ（jade.svg。コメントを除いたもの）
pub const LOGO_SVG: &str = "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 256 256\"> <g transform=\"translate(128 128) scale(1.17) translate(-116 -131)\"> <g transform=\"translate(12 0) rotate(-28 128 128)\"> <path d=\"M128 42 A86 86 0 0 0 128 214 A43 43 0 0 1 128 128 A43 43 0 0 0 128 42 Z\" fill=\"none\" stroke=\"#22785E\" stroke-width=\"18\" stroke-linejoin=\"round\"/> <path d=\"M128 42 A86 86 0 0 0 128 214 A43 43 0 0 1 128 128 A43 43 0 0 0 128 42 Z\" fill=\"#3FB58C\" stroke=\"#3FB58C\" stroke-width=\"16\" stroke-linejoin=\"round\"/> <path d=\"M70 92 A72 72 0 0 0 66 156\" fill=\"none\" stroke=\"#A6EBCD\" stroke-width=\"9\" stroke-linecap=\"round\" opacity=\".75\"/> <circle cx=\"128\" cy=\"83\" r=\"15\" fill=\"#1B5E4B\"/> </g> </g> </svg>";
