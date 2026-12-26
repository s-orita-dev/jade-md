//! 出力（HTML・PDF・印刷。W6）のための、WebView2 への依頼の型（GPUI にも WebView2 にも依存しない）。
//!
//! 編集欄の図・式（`job.rs`）と違い、出力は「頼んだ 1 回だけ使う結果」なので、表に覚えさせない。
//! 図と式は、HTML に埋め込む形（Mermaid の SVG・KaTeX の MathML）で返す。
//! PDF と印刷は、組み立てた HTML を WebView2 で開いて、PrintToPdf・印刷の画面にする。

use crate::i18n::tr;
use std::path::PathBuf;

use futures_channel::oneshot;

use super::job::error_line;

/// HTML に埋め込む部品 1 つ
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Piece {
    /// ```mermaid の中身 → SVG（出力は印刷向けに、常に明るい配色）
    Mermaid(String),
    /// ```mermaid の中身 → resvg で画像にできる SVG（字を <text> で持つ。書式付きコピー）
    Picture(String),
    /// 式 → MathML（Chromium が描くので、KaTeX の CSS・フォントは要らない）
    Math { tex: String, display: bool },
}

/// PDF の用紙と余白（Electron 版 `main/files.js` の `printToPDF({ pageSize: 'A4', printBackground: true, margins: { marginType: 'default' } })` と同じ）
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PdfLayout {
    /// 用紙の幅・高さ（インチ。縦向き）
    pub width_in: f64,
    pub height_in: f64,
    /// 余白（インチ。4 辺とも同じ）。Chromium の既定の余白（1cm = 0.4 インチ）
    pub margin_in: f64,
    /// 背景の色・画像を印刷する（コールアウト・コードブロックの地が出る）
    pub backgrounds: bool,
    /// ヘッダー・フッター（日付・ページ番号）を付ける。Electron 版は付けない
    pub header_footer: bool,
}

impl PdfLayout {
    /// A4 縦（210 × 297mm）
    pub const A4: Self = Self {
        width_in: 8.27,
        height_in: 11.69,
        margin_in: 0.4,
        backgrounds: true,
        header_footer: false,
    };
}

/// WebView2 のスレッドに頼む出力の仕事
pub enum Task {
    /// 図と式を埋め込む形にする。結果は `pieces` と同じ順（1 つずつ成功・失敗）
    Pieces {
        pieces: Vec<Piece>,
        reply: oneshot::Sender<Result<Vec<Result<String, String>>, String>>,
    },
    /// HTML を開いて、PDF にして `to` へ書く
    Pdf {
        html: String,
        to: PathBuf,
        layout: PdfLayout,
        reply: oneshot::Sender<Result<(), String>>,
    },
    /// HTML を開いて、印刷の画面を出す
    Print {
        html: String,
        reply: oneshot::Sender<Result<(), String>>,
    },
}

impl Task {
    /// 仕事を始められないとき（WebView2 が無い・終わった）に、頼んだ側へ理由を返す
    pub fn fail(self, why: &str) {
        match self {
            Task::Pieces { reply, .. } => drop(reply.send(Err(why.to_owned()))),
            Task::Pdf { reply, .. } | Task::Print { reply, .. } => {
                drop(reply.send(Err(why.to_owned())));
            }
        }
    }
}

/// 描画のページの `exportPieces(json)` を呼ぶ式
pub fn pieces_expr(pieces: &[Piece]) -> String {
    let list: Vec<serde_json::Value> = pieces
        .iter()
        .map(|p| match p {
            Piece::Mermaid(code) => serde_json::json!({ "mermaid": code }),
            Piece::Picture(code) => serde_json::json!({ "picture": code }),
            Piece::Math { tex, display } => serde_json::json!({ "math": tex, "display": display }),
        })
        .collect();
    // JSON の文字列を、さらに JS の文字列として渡す（式の中の引用符・改行をそのまま安全に渡すため）
    let json = serde_json::Value::Array(list).to_string();
    let literal = serde_json::Value::String(json);
    format!("exportPieces({literal})")
}

/// `exportPieces` の結果（JSON 文字列。`[{ ok } | { err }]`）を読む。個数が合わなければ全部失敗にする
pub fn parse_pieces(json: &str, count: usize) -> Vec<Result<String, String>> {
    let fail = |why: String| vec![Err(why); count];
    let Ok(serde_json::Value::Array(items)) = serde_json::from_str::<serde_json::Value>(json)
    else {
        return fail(tr("描画の結果を読めません").into());
    };
    if items.len() != count {
        return fail(tr("描画の結果の数が合いません").into());
    }
    items
        .iter()
        .map(|v| match (v["ok"].as_str(), v["err"].as_str()) {
            (Some(ok), _) => Ok(ok.to_owned()),
            (None, Some(err)) => Err(error_line(err)),
            _ => Err(tr("描画の結果がありません").into()),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 部品を_js_の式にする() {
        let expr = pieces_expr(&[
            Piece::Mermaid("graph TD\n  A-->B \"x\"".into()),
            Piece::Math {
                tex: r"\frac{1}{2}".into(),
                display: true,
            },
        ]);
        assert!(expr.starts_with("exportPieces(\""));
        // 引用符・改行・バックスラッシュが、式の文字列の中で壊れない（2 段に符号化してある）
        let inner: String = serde_json::from_str(&expr["exportPieces(".len()..expr.len() - 1])
            .expect("JS の文字列");
        let list: serde_json::Value = serde_json::from_str(&inner).expect("JSON");
        assert_eq!(list[0]["mermaid"], "graph TD\n  A-->B \"x\"");
        assert_eq!(list[1]["math"], r"\frac{1}{2}");
        assert_eq!(list[1]["display"], true);
    }

    #[test]
    fn 結果を部品ごとに読む() {
        let r = parse_pieces(
            r#"[{"ok":"<svg/>"},{"err":"Error: Parse error on line 2:\n at x"}]"#,
            2,
        );
        assert_eq!(r[0], Ok("<svg/>".into()));
        assert_eq!(r[1], Err("Parse error on line 2:".into()));
        // 個数が違う・壊れた結果は、全部失敗にする
        assert!(parse_pieces("[]", 1)[0].is_err());
        assert!(parse_pieces("x", 2).iter().all(Result::is_err));
        assert!(parse_pieces("[]", 0).is_empty());
    }

    #[test]
    fn a4_縦で余白は_1cm_ヘッダーは付けない() {
        let a4 = PdfLayout::A4;
        // 210 × 297mm（インチで 8.27 × 11.69）
        assert!((a4.width_in * 25.4 - 210.).abs() < 0.5);
        assert!((a4.height_in * 25.4 - 297.).abs() < 0.5);
        assert!((a4.margin_in * 25.4 - 10.).abs() < 0.5);
        assert!(a4.backgrounds && !a4.header_footer);
    }
}
