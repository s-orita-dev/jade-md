//! 英語の表（i18n/en/**/*.tsv）を全部 `include_str!` で埋め込む並びを作る（src/i18n.rs の TABLE）。
//! 表のファイルを足しても、ここを書き換えずに済むように、フォルダを見て並べる（後の会話が別々の場所の表を足しても、
//! 同じファイルを触らない）。jade-gpui の build.rs も同じ作り

use std::path::{Path, PathBuf};

fn tsv_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let p = e.path();
        if p.is_dir() {
            tsv_files(&p, out);
        } else if p.extension().is_some_and(|x| x == "tsv") {
            out.push(p);
        }
    }
}

fn main() {
    let dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("cargo が渡す"))
        .join("i18n")
        .join("en");
    println!("cargo:rerun-if-changed={}", dir.display());
    let mut files = Vec::new();
    tsv_files(&dir, &mut files);
    files.sort();
    let mut code = String::from("&[\n");
    for f in &files {
        println!("cargo:rerun-if-changed={}", f.display());
        let name = f.strip_prefix(&dir).unwrap_or(f).display().to_string();
        code.push_str(&format!(
            "    ({name:?}, include_str!({:?})),\n",
            f.display().to_string()
        ));
    }
    code.push(']');
    let out = PathBuf::from(std::env::var("OUT_DIR").expect("cargo が渡す")).join("i18n_en.rs");
    std::fs::write(out, code).expect("OUT_DIR に書ける");
}
