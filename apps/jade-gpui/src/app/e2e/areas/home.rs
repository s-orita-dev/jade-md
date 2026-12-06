//! Electron 版の home.test.js を書き起こしたケース（tools/e2e/cases/home.test.mjs）が使う、状態と命令。
//! 足し方は tools/e2e/README.md の「状態の出口を足す」。

use super::prelude::*;

/// 状態の `home` の段（前の描画で描いたもの）:
///   - `mode`: 空の画面の種類。`welcome`（ようこそ）・`start`（よく使う操作だけ）・`home`（ホーム）。どれも描いていなければ null
///   - `heading`: ホームの見出し（今日の日付）
///   - `sections`: 欄の名前 → 行のメモ [{ file, title, excerpt, time, status }]（描いた順。行の e2e::target の名前から作る）
pub(super) fn state(
    app: &mut JadeApp,
    _window: &mut Window,
    _cx: &mut Context<JadeApp>,
) -> Option<Value> {
    let shown = |id: &str| {
        gpui::painted_elements()
            .iter()
            .any(|e| e.id == id && e.visible.is_some())
    };
    let mode = if shown("welcome-open-root") {
        Some("welcome")
    } else if shown("start-new") {
        Some("start")
    } else if shown("home") {
        Some("home")
    } else {
        None
    };
    // 描いた行（home:<欄の名前>:<仮想パス>）を、上から順に
    let mut rows: Vec<(f32, String, String)> = super::super::TARGETS.with(|t| {
        t.borrow()
            .iter()
            .filter_map(|(name, b)| {
                let rest = name.strip_prefix("home:")?;
                let (sec, file) = rest.split_once(':')?;
                Some((f32::from(b.origin.y), sec.to_owned(), file.to_owned()))
            })
            .collect()
    });
    rows.sort_by(|a, b| a.0.total_cmp(&b.0));
    let vault = app.vault.as_ref();
    let now = crate::clock::now_with_offset();
    let mut sections = serde_json::Map::new();
    for (_, sec, file) in rows {
        let memo = vault.and_then(|v| v.find(&file).map(|i| (v, i)));
        let row = memo.map(|(v, i)| {
            let m = &v.memos()[i];
            json!({
                "file": file,
                "title": m.title,
                "excerpt": super::super::super::home::home_excerpt(&m.body),
                "time": now.map(|(n, off)| crate::clock::rel_time(m.updated_ms, n, off)),
                "status": v.status_of(i).map(|s| s.key()),
            })
        });
        if let Value::Array(list) = sections
            .entry(sec)
            .or_insert_with(|| Value::Array(Vec::new()))
        {
            list.push(row.unwrap_or(Value::Null));
        }
    }
    let heading = crate::clock::now().map(|t| t.home_title().0);
    Some(json!({ "mode": mode, "heading": heading, "sections": sections }))
}

/// `home.<名前>` の命令（知らない名前なら None）
pub(super) fn command(
    _app: &mut JadeApp,
    _name: &str,
    _req: &Value,
    _window: &mut Window,
    _cx: &mut Context<JadeApp>,
) -> Option<Result<Value, String>> {
    None
}
