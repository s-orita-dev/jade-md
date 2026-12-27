//! Electron 版の sidebar.test.js を書き起こしたケース（tools/e2e/cases/sidebar.test.mjs）が使う、状態と命令。
//! 足し方は tools/e2e/README.md の「状態の出口を足す」。

use super::prelude::*;

/// 状態の `sidebar` の段:
///   - `favorites`: お気に入りの欄に出ているメモ（[{ file, title }]）
///   - `open`: 欄の開閉 { fav, status, tag }。`shown`: サイドバーを出しているか
///   - `status`: ステータスの欄の行 [{ key, n, active, id }]（id は行の要素の id）
///   - `tags`: タグの欄の行（閉じた親の子は出さない）[{ tag, n, active, id, arrow }]、`tag_kinds`: 見出しの数
///   - `side_path`: サイドバーの下のフルパスの文字
///   - `search_rows`: 検索している間の一覧の行（dir:<仮想パス>・memo:<仮想パス>。上から）
///   - `search_errors`: 条件にできなかった語の文（検索欄の下の案内は、これを「 / 」でつないだ 1 行。詳しい理由は #search-error の吹き出し）、`search_invalid`: 検索欄を赤い枠にしているか
pub(super) fn state(
    app: &mut JadeApp,
    _window: &mut Window,
    cx: &mut Context<JadeApp>,
) -> Option<Value> {
    let vault = app.vault.as_ref()?;
    let favs: Vec<Value> = app
        .marks
        .favorites()
        .iter()
        .filter_map(|f| vault.find(f).and_then(|i| vault.memos().get(i)))
        .map(|m| json!({ "file": m.file, "title": m.title }))
        .collect();
    let query = app.search.read(cx).text().trim().to_lowercase();
    let status: Vec<Value> = app
        .status_counts
        .iter()
        .filter(|(_, n)| *n > 0)
        .map(|&(s, n)| {
            json!({
                "key": s.key(),
                "n": n,
                "active": super::super::super::side_panes::status_active(&query, s),
                "id": format!("status-{}", s as usize),
            })
        })
        .collect();
    let mut flat = Vec::new();
    flatten_tags(&app.tag_tree, 0, &app.tags_closed, &mut flat);
    let tags: Vec<Value> = flat
        .into_iter()
        .map(|(n, _)| {
            let id = stable_id(&n.path.to_lowercase());
            json!({
                "tag": n.path,
                "n": n.count,
                "active": super::super::super::side_panes::tag_active(&query, &n.path),
                "id": format!("tag-{id}"),
                "arrow": format!("tag-arrow-{id}"),
            })
        })
        .collect();
    Some(json!({
        "favorites": favs,
        "open": { "fav": app.favorites_open, "status": app.side_status_open, "tag": app.side_tags_open },
        "shown": app.show_sidebar,
        // 描いているか（狭い窓の分割で畳んでいる間・共有モードの間は false）と、狭い窓の分割で畳んでいるか
        "drawn": app.sidebar_drawn(),
        "yielded": app.side_yielded(),
        // 情報パネルを描いているか（共有中は隠す）。一番上の段の右のペインが窓の持ち場に接するかを、E2E が決める（tools/e2e/topbar.mjs）
        "panel": app.show_panel && !crate::share::is_sharing(),
        "status": status,
        "tags": tags,
        "tag_kinds": count_own(&app.tag_tree),
        // ツリーより上に出している行（上から。new・status-head・status:鍵・tag-head・tag:タグ・tag-more:数・tag-none・fav-head・fav:仮想パス）
        "heads": app.side_list.heads().iter().map(head_name).collect::<Vec<_>>(),
        // 一覧の一番上に見えている行の番号（上の行も数える）
        "top": app.side_list.state.logical_scroll_top().item_ix,
        "side_path": app.side_path_text(),
        // ツリーとお気に入りの行の高さ（論理ピクセル。描いた枠は画面の画素にそろえるので、行の数を掛けると誤差が膨らむ）
        "row_h": f32::from(super::super::super::sidebar::tree_row_h()),
        // 検索欄の下の案内（条件にできなかった語の理由。#search-error）と、欄を赤い枠にしているか（#search.invalid）
        "search_errors": app.query_errors.iter().map(|e| &e.text).collect::<Vec<_>>(),
        "search_invalid": !app.query_errors.is_empty(),
        // 検索している間の一覧の行（上から。フォルダは dir:<仮想パス>、メモは memo:<仮想パス>）
        "search_rows": app.search_rows.iter().filter_map(|r| match r {
            TreeRow::Dir { path, .. } => Some(format!("dir:{path}")),
            TreeRow::Memo { idx, .. } => vault.memos().get(*idx).map(|m| format!("memo:{}", m.file)),
            _ => None,
        }).collect::<Vec<_>>(),
    }))
}

fn head_name(h: &super::super::super::side_list::HeadRow) -> String {
    use super::super::super::side_list::HeadRow as H;
    match h {
        H::NewMemo => "new".into(),
        H::StatusHead => "status-head".into(),
        H::Status(s, _) => format!("status:{}", s.key()),
        H::TagHead { .. } => "tag-head".into(),
        H::Tag(t) => format!("tag:{}", t.path),
        H::TagMore(n) => format!("tag-more:{n}"),
        H::TagNone => "tag-none".into(),
        H::FavHead => "fav-head".into(),
        H::Fav { file, .. } => format!("fav:{file}"),
    }
}

/// `sidebar.<名前>` の命令（知らない名前なら None）
///   - `file_drag` {kind: enter・move・leave・drop, target, paths, shift}: エクスプローラーからファイルを持ってきた出来事を 1 つ流す
///     （Electron 版の DragEvent の dragover・dragleave・drop。target は押す所の名前で、その真ん中に持ってくる。
///     shift は、落とすときに Shift を押しているか）
pub(super) fn command(
    _app: &mut JadeApp,
    name: &str,
    req: &Value,
    window: &mut Window,
    cx: &mut Context<JadeApp>,
) -> Option<Result<Value, String>> {
    match name {
        "file_drag" => Some(file_drag(req, window, cx)),
        _ => None,
    }
}

/// ファイルを持ってきた出来事を流す。この命令は JadeApp を借りている間に動くので、窓へ流すのは借りが終わった後にする
/// （出来事の受け手が JadeApp を借りるため）
fn file_drag(req: &Value, window: &mut Window, cx: &mut Context<JadeApp>) -> Result<Value, String> {
    use gpui::{FileDropEvent, Modifiers, ModifiersChangedEvent, PlatformInput};
    let kind = req.get("kind").and_then(Value::as_str).unwrap_or("");
    let at = || {
        let name = req.get("target").and_then(Value::as_str).unwrap_or("");
        super::super::center_of(name)
    };
    let event = match kind {
        "enter" => {
            let paths: Vec<std::path::PathBuf> = req
                .get("paths")
                .and_then(Value::as_array)
                .map(|a| a.iter().filter_map(Value::as_str).map(Into::into).collect())
                .unwrap_or_default();
            FileDropEvent::Entered {
                position: at()?,
                paths: gpui::e2e_external_paths(paths),
            }
        }
        "move" => FileDropEvent::Pending { position: at()? },
        "leave" => FileDropEvent::Exited,
        "drop" => {
            let position = at()?;
            let shift = req.get("shift").and_then(Value::as_bool).unwrap_or(false);
            // OS から落とされたときと同じ順（vendor/gpui の windows/window.rs の Drop）: 修飾キー → 落とす
            let keys = move |shift| {
                PlatformInput::ModifiersChanged(ModifiersChangedEvent {
                    modifiers: Modifiers {
                        shift,
                        ..Default::default()
                    },
                    capslock: Default::default(),
                })
            };
            window.defer(cx, move |window, cx| {
                window.dispatch_event(keys(shift), cx);
                window.dispatch_event(
                    PlatformInput::FileDrop(FileDropEvent::Submit { position }),
                    cx,
                );
                window.dispatch_event(keys(false), cx);
            });
            return Ok(Value::Null);
        }
        _ => return Err(format!("知らない kind: {kind}")),
    };
    window.defer(cx, move |window, cx| {
        window.dispatch_event(PlatformInput::FileDrop(event), cx);
    });
    Ok(Value::Null)
}
