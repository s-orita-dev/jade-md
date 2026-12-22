//! タイトルバーまわり（窓のボタン・パレット・お知らせ）の寸法と、アプリのロゴ。
//! 値は Electron 版の style.css 219〜252・1156〜1166 行から写したもので、jade-rs で持つ（前は tools/gen-titlebar.mjs が作っていた）

/// 中央の欄（パンくず）の最大の幅
pub const CENTER_MAX: f32 = 560.0;

/// パンくずの高さ・左右の余白・中のすき間・キーの説明の左のすき間
pub const CRUMB_H: f32 = 26.0;
pub const CRUMB_GAP: f32 = 4.0;
pub const KBD_GAP: f32 = 6.0;

/// 窓の操作ボタンの幅と、絵の上の余白（絵は 24px の枠）
pub const WIN_BTN_W: f32 = 46.0;
pub const WIN_ICON_TOP: f32 = 6.0;

/// 閉じるボタンに乗ったときの地と絵の色（Windows 11 と同じ。テーマによらない）
pub const CLOSE_HOVER_BG: u32 = 0xe81123ff;
pub const CLOSE_HOVER_TEXT: u32 = 0xffffffff;

/// パレット: 入力欄の左右の余白
pub const CMD_INPUT_PAD_X: f32 = 10.0;

/// パレット: 結果の箱の入力欄からの間・内の余白・最大の高さ（窓の高さの割合と px の小さい方）
pub const CMD_LIST_GAP: f32 = 4.0;
pub const CMD_LIST_PAD: f32 = 4.0;
pub const CMD_LIST_MAX_VH: f32 = 0.6;
pub const CMD_LIST_MAX_H: f32 = 440.0;

/// パレット: 候補の行のすき間・上下と左右の余白・アイコンの大きさ
pub const CMD_ROW_GAP: f32 = 8.0;
pub const CMD_ROW_PAD_Y: f32 = 4.0;
pub const CMD_ROW_PAD_X: f32 = 10.0;
pub const CMD_ICON: f32 = 14.0;

/// パレット: 見出しの階層（H1〜H6）の幅・階層ごとの字下げ・キーの左のすき間・キーの書体・案内の行の上の間
pub const CMD_LV_W: f32 = 22.0;
pub const CMD_HEAD_INDENT: f32 = 12.0;
pub const CMD_KBD_GAP: f32 = 12.0;
pub const CMD_KBD_FONT: &str = "Segoe UI";
pub const CMD_HINT_TOP: f32 = 4.0;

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
