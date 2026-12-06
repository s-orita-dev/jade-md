//! 案 C: Rust だけで SVG にする。比べる相手として、図と式のそれぞれで crates.io の候補を試す。
//!   図: merman 0.11（Mermaid との同等を目指す実装）、mermaid-rs-renderer 0.3（速さを売りにする実装）
//!   式: latex-rust 3.0（TeX の組版規則で配置し、STIX Two Math の字形をパスで出す）

use std::sync::OnceLock;

use crate::webview::Res;
use crate::{Kind, Stats, WARM_N, time_n};

pub struct Candidate {
    pub id: &'static str,
    pub label: &'static str,
    pub result: Res<(String, Stats)>,
}

fn e<E: std::fmt::Display>(x: E) -> String {
    x.to_string()
}

fn merman(src: &str) -> Res<String> {
    use merman::{OperationControl, RenderOutput, RenderRequest, Renderer, SvgRequest};
    static R: OnceLock<Renderer> = OnceLock::new();
    let r = R.get_or_init(Renderer::new);
    // 案 A と同じく、ラベルを foreignObject でなく <text> にする（resvg は foreignObject を描かない）
    let src = format!("%%{{init: {{\"htmlLabels\": false, \"flowchart\": {{\"htmlLabels\": false}}}}}}%%\n{src}");
    match r.render(RenderRequest::svg(&src, OperationControl::new(), SvgRequest::default())).map_err(e)? {
        RenderOutput::Svg(Some(svg)) => Ok(svg.svg().to_string()),
        _ => Err("図として読めなかった".into()),
    }
}

fn mmdr(src: &str) -> Res<String> {
    mermaid_rs_renderer::render(src).map_err(e)
}

fn latex(src: &str, display: bool) -> Res<String> {
    use latex_rust::{MathFont, SvgOptions, latex_to_svg};
    static F: OnceLock<MathFont> = OnceLock::new();
    let font = F.get_or_init(|| MathFont::stix_two_math().expect("STIX Two Math"));
    let mut opt = SvgOptions::new();
    opt.display = display;
    // KaTeX 側（16px × 1.21）とおよそ同じ大きさにそろえる
    opt.font_size_pt = latex_rust::Dim::from_i64(15);
    latex_to_svg(src, font, &opt).map_err(|x| format!("{x:?}"))
}

pub fn render(kind: Kind, src: &str) -> Vec<Candidate> {
    let run = |f: &dyn Fn() -> Res<String>| -> Res<(String, Stats)> {
        // 1 回目は表やフォントの用意を含むので、数に入れない
        f()?;
        let (st, svg) = time_n(WARM_N, f)?;
        Ok((svg, st))
    };
    match kind {
        Kind::Mermaid => {
            // 毎回ちがう注釈を足して、結果を使い回す仕組みがあっても当たらないようにする（測った数が本当に描いた時間か確かめるため）
            let n = std::cell::Cell::new(0u32);
            let vary = || {
                n.set(n.get() + 1);
                format!("{src}
%% run {}", n.get())
            };
            vec![
                Candidate { id: "merman", label: "merman 0.11（Rust）", result: run(&|| merman(&vary())) },
                Candidate { id: "mmdr", label: "mermaid-rs-renderer 0.3（Rust）", result: run(&|| mmdr(&vary())) },
            ]
        }
        Kind::Math { display } => {
            vec![Candidate { id: "latex", label: "latex-rust 3.0（Rust）", result: run(&|| latex(src, display)) }]
        }
    }
}
