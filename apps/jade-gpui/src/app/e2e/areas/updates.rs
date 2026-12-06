//! Electron 版の updates.test.js を書き起こしたケース（tools/e2e/cases/updates.test.mjs）が使う、状態と命令。
//! 足し方は tools/e2e/README.md の「状態の出口を足す」。

use super::prelude::*;

/// 状態の `updates` の段: 用意した版（「今すぐ再起動」の元。無ければ null）と、設定の情報のページの更新の状態の文
///   （settings.rs の render_info_rows が描く文と同じ関数で作る。Electron 版の #settings-update-status）
pub(super) fn state(
    app: &mut JadeApp,
    _window: &mut Window,
    _cx: &mut Context<JadeApp>,
) -> Option<Value> {
    let manual = app
        .update_manual
        .as_ref()
        .map(|(c, l)| (c.as_str(), l.as_str()));
    let ready = app.update_ready.as_ref().map(|r| r.version.as_str());
    let status = super::super::super::update::update_status_text(ready, manual);
    Some(json!({ "ready": ready, "status": status }))
}

/// `updates.<名前>` の命令（知らない名前なら None）
/// - `check_installed`: 起動の後の更新の確認を、インストールした Jade として行う（Electron 版の KM_TEST_UPDATE_INSTALLED）。
///   E2E の exe は target の下にあり、隣にアンインストーラーが無いので入れ替えられない（self_update::installed）。
///   ふつうの確認は「手で入れ替えてください」になる。ここでは設定の「更新の確認先」の版の情報だけを読み、新しければ、
///   入れ替えの用意（インストーラーを手元に写す・終わるときに起こすものとして覚える）はせずに、
///   用意できたときと同じお知らせと「今すぐ再起動」を出す
pub(super) fn command(
    app: &mut JadeApp,
    name: &str,
    _req: &Value,
    _window: &mut Window,
    cx: &mut Context<JadeApp>,
) -> Option<Result<Value, String>> {
    if name != "check_installed" {
        return None;
    }
    let Some(dir) = crate::prefs::update_dir() else {
        return Some(Err("設定の「更新の確認先」がありません".into()));
    };
    let latest = match crate::update_check::check(&dir, env!("CARGO_PKG_VERSION")) {
        Ok(crate::update_check::Checked::Newer { latest, .. }) => latest,
        Ok(_) => return Some(Ok(json!({ "newer": false }))),
        Err(e) => return Some(Err(e)),
    };
    // 文言と「今すぐ再起動」は、update.rs の show_update_outcome の Outcome::Ready と同じ
    app.notify_button(
        format!("新しい版（{latest}）を用意しました。Jade を終了したときに入れ替わります"),
        super::super::super::notice::NoticeButton::RestartForUpdate,
    );
    // インストーラーの場所は空にする: 確かめで「今すぐ再起動」を最後まで進めても、restart_into_update が
    // 「見つかりません」と知らせて止まり、終わらず、何も起こさない（self_update::launch_on_quit も呼ばない）
    app.update_ready = Some(crate::self_update::PreparedUpdate {
        version: latest.clone(),
        installer: std::path::PathBuf::new(),
    });
    cx.notify();
    Some(Ok(json!({ "newer": true, "latest": latest })))
}
