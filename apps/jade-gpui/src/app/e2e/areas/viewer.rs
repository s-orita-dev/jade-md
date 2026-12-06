//! Electron 版の viewer.test.js を書き起こしたケース（tools/e2e/cases/viewer.test.mjs）が使う、状態と命令。
//! 足し方は tools/e2e/README.md の「状態の出口を足す」。

use super::prelude::*;

/// 状態の `viewer` の段:
///   `files`: ツリーに出すメモ以外のファイルの仮想パス（並べ替えたもの。Electron 版の state.files）
///   `view`: 開いているタブの拡大表示・画像のタブの倍率と位置（editor/lightbox.rs の e2e_lightbox。Electron 版の shownFileState）
///   `tree_exts`: 設定「ツリーに出す拡張子」の値。`chips`: その欄の下の候補の札の文（設定の画面を出している間だけ）
///   `entries`: 同じファイルを、アプリの持つ順（一覧の行の id `tree-file-<番号>`・`tree-file-open-<番号>` の番号）で
///   `list_items`: 設定の「一覧」の頁の項目の並び（[{ key, group }]。画面はこの順に見出しの下へ並べる。pref_items.rs）
///   `zoom`: 画面全体の倍率（Ctrl+ホイール・Ctrl+＋ の本文の拡大。Electron 版の --zoom）
///   `box`: ルートごとに、Box Drive の中か（Electron 版の state.roots[i].box）
///   `opening`: 既定のアプリで開いている途中のファイルの仮想パス（行にくるくる回る印を出しているもの。並べ替えたもの）
///   `cached_images`: 開いているタブの編集欄の入れ物に読み込んだ画像の数（タブを閉じると捨てるもの。editor/render.rs）
///   `app_assets`: GPUI のアプリ全体の読み込みの入れ物が持っているものの数（ここに入った画像は、閉じても捨てない）
///   `scaled`: 開いているタブの本文の画像を、描く大きさに縮めて解いた幅（[[ファイル名, 画素]]。editor/scaled_images.rs）
///   `scaled_sizes`: 同じ物の、実際に解いた画素の大きさ（[[ファイル名, 幅, 高さ]]。テクスチャの上限に収めて、頼んだ幅より小さいこともある）
pub(super) fn state(
    app: &mut JadeApp,
    _window: &mut Window,
    cx: &mut Context<JadeApp>,
) -> Option<Value> {
    let mut files: Vec<&str> = app.files.iter().map(|f| f.file.as_str()).collect();
    files.sort();
    let entries: Vec<&str> = app.files.iter().map(|f| f.file.as_str()).collect();
    let list_items: Vec<Value> = crate::pref_items::items_of(crate::pref_items::Page::List)
        .map(|it| json!({ "key": it.key, "group": it.group }))
        .collect();
    let view = app
        .doc
        .as_ref()
        .and_then(|d| d.editor.read(cx).e2e_lightbox());
    let tree_exts = crate::prefs::str_of("treeExts").unwrap_or_default();
    let chips: Option<Vec<String>> = app.settings.as_ref().map(|_| {
        crate::app::ext_chips::candidates(&app.ext_counts, &tree_exts)
            .into_iter()
            .map(|(_, label)| label)
            .collect()
    });
    let boxed: Vec<bool> = app
        .roots
        .iter()
        .map(|r| crate::box_link::is_in_box(&r.dir))
        .collect();
    let mut opening: Vec<&str> = app.opening.keys().map(String::as_str).collect();
    opening.sort();
    Some(json!({
        "files": files,
        "opening": opening,
        "cached_images": app.doc.as_ref().map(|d| d.editor.read(cx).e2e_cached_images(cx)),
        "app_assets": cx.loading_asset_count(),
        "scaled": app.doc.as_ref().map(|d| d.editor.read(cx).e2e_scaled_widths(cx)),
        "scaled_sizes": app.doc.as_ref().map(|d| d.editor.read(cx).e2e_scaled_sizes(cx)),
        // 縮めて解く入れ物で、同時に解いた数の最大（2 まで。scaled_images.rs の MAX_DECODES）
        "decode_peak": app.doc.as_ref().map(|d| d.editor.read(cx).e2e_decode_peak(cx)),
        // 写真を解くときに作った画素の入れ物の、いちばん大きい物（KiB。アプリ全体。scaled_images.rs の decode_buffer_peak）
        "decode_buffer_peak_kb": crate::editor::e2e_decode_buffer_peak() >> 10,
        "entries": entries,
        "list_items": list_items,
        "view": view,
        "tree_exts": tree_exts,
        "chips": chips,
        "zoom": app.zoom,
        "box": boxed,
    }))
}

/// `viewer.<名前>` の命令
///   - `set_pref_text` {key, value, commit?}: 設定の画面の、項目 key の入力欄の文字を value にする。commit（既定 true）なら値を決める（Enter。Electron 版の setItem の change）
///   - `open_in_box` {file}: 仮想パスのファイル・フォルダを Box.com で開く（Electron 版の window.api.openInBox）
pub(super) fn command(
    app: &mut JadeApp,
    name: &str,
    req: &Value,
    _window: &mut Window,
    cx: &mut Context<JadeApp>,
) -> Option<Result<Value, String>> {
    let text = |n: &str| req.get(n).and_then(Value::as_str).unwrap_or("").to_owned();
    match name {
        "set_pref_text" => {
            let key = text("key");
            let Some(input) = app.settings.as_ref().and_then(|s| s.e2e_input(&key)) else {
                return Some(Err(format!("設定の画面に「{key}」の欄がありません")));
            };
            let value = text("value");
            // commit（既定 true）: 欄の値を決める（Enter を押したのと同じ。Electron 版の setItem の change）。
            //   false なら打っただけ（欄を離れていない）
            let commit = req.get("commit").and_then(Value::as_bool).unwrap_or(true);
            input.update(cx, |i, cx| {
                i.set_text(value, cx);
                if commit {
                    cx.emit(crate::text_input::InputEvent::Submitted);
                }
            });
            Some(Ok(Value::Null))
        }
        "open_in_box" => {
            let file = text("file");
            let Some(path) = app.real_path(&file) else {
                return Some(Err(format!("場所が分かりません: {file}")));
            };
            app.open_in_box(path, cx);
            Some(Ok(Value::Null))
        }
        _ => None,
    }
}
