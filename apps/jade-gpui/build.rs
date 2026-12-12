//! exe にアイコンと版の情報を埋め込む（Windows のみ）。
//! - アイコンの ID は 1。GPUI は ID 1 のアイコンを窓とタスクバーのアイコンに使う（gpui の platform.rs の load_icon）
//! - 版は Cargo.toml の version。エクスプローラーのプロパティと、tools/dist が置く前の確認（exe の版 = Cargo.toml の版）で使う
//! - .rc は版を書き込むので、OUT_DIR に毎回作る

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

/// 英語の表（i18n/en/**/*.tsv）を全部 `include_str!` で埋め込む並び（OUT_DIR/i18n_en.rs。src/i18n.rs の TABLE）。
/// 表のファイルを足しても、ここを書き換えずに済むように、フォルダを見て並べる（jade-core の build.rs と同じ作り）
fn i18n_tables() {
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

fn main() {
    i18n_tables();
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("cargo が渡す"));
    let icon = dir.join("assets").join("icon.ico");
    println!("cargo:rerun-if-changed={}", icon.display());

    let version = env!("CARGO_PKG_VERSION");
    // FILEVERSION は数 4 つ。足りない所と数でない所は 0（1.2.3-beta などは使わない）
    let mut nums = [0u16; 4];
    for (slot, s) in nums.iter_mut().zip(version.split('.')) {
        *slot = s.parse().unwrap_or(0);
    }
    let [a, b, c, d] = nums;
    // .rc の文字列の中の \ は 2 つに重ねる
    let icon_path = icon.display().to_string().replace('\\', "\\\\");
    let rc = format!(
        r#"#pragma code_page(65001)
1 ICON "{icon_path}"
1 VERSIONINFO
FILEVERSION {a},{b},{c},{d}
PRODUCTVERSION {a},{b},{c},{d}
FILEOS 0x40004
FILETYPE 0x1
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "041104b0"
    BEGIN
      VALUE "FileDescription", "Jade"
      VALUE "FileVersion", "{version}"
      VALUE "InternalName", "Jade"
      VALUE "OriginalFilename", "Jade.exe"
      VALUE "ProductName", "Jade"
      VALUE "ProductVersion", "{version}"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x0411, 1200
  END
END
"#
    );
    let out = PathBuf::from(std::env::var("OUT_DIR").expect("cargo が渡す")).join("jade-gpui.rc");
    std::fs::write(&out, rc).expect("OUT_DIR に書ける");
    embed_resource::compile(&out, embed_resource::NONE)
        .manifest_optional()
        .expect("アイコンと版の情報を埋め込めない（Windows SDK の rc.exe が要る）");
}
