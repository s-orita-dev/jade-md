//! 常駐（S7）の、JadeApp 側。トレイ・ホットキーそのものは crate::resident にある。

use gpui::Context;

use super::JadeApp;
use crate::i18n::{tf, tr};
use crate::resident::{Hotkey, Resident};

impl JadeApp {
    /// 常駐を持たせて、設定の呼び出しのキーを登録する
    pub fn set_resident(&mut self, r: Resident, cx: &mut Context<Self>) {
        self.resident = Some(r);
        self.apply_hotkey(cx);
    }

    /// トレイを作れなかった（× で終わる）ことを知らせる
    pub fn resident_failed(&mut self, error: &str, cx: &mut Context<Self>) {
        self.notify(tf!(
            "トレイに常駐できません（× で終了します）: {error}",
            error = error
        ));
        cx.notify();
    }

    /// 共有中に書き留め窓のキーが押された（窓は出さない）ことを知らせる
    pub fn capture_refused_in_share(&mut self, cx: &mut Context<Self>) {
        self.notice =
            Some(tr("共有モード中は書き留め窓を開けません（F5 で共有モードを終了します）").into());
        cx.notify();
    }

    /// 設定の呼び出しのキーと書き留め窓のキーを登録し直す。登録できなければ知らせる
    pub(super) fn apply_hotkey(&mut self, cx: &mut Context<Self>) {
        let Some(r) = self.resident.as_mut() else {
            return;
        };
        let keys = [
            (Hotkey::Main, crate::prefs::hotkey()),
            (Hotkey::Capture, crate::prefs::capture_hotkey()),
        ];
        let failed: Vec<String> = keys
            .into_iter()
            .filter_map(|(which, key)| r.apply_hotkey(which, key.as_deref()).err())
            .collect();
        for e in failed {
            self.notify(e);
            cx.notify();
        }
    }

    /// × で隠すか（Electron 版の `!closeToTray || !tray` の逆。トレイが無ければ、隠すと戻せないので終わる）
    pub fn closes_to_tray(&self) -> bool {
        self.resident.is_some() && crate::prefs::close_to_tray()
    }

    /// × でトレイに隠した: 初めてのときだけ、トレイに残っていることを知らせる
    pub fn hinted_tray(&self) {
        if let Some(r) = &self.resident {
            r.hint_tray_once();
        }
    }

    /// 書き留め窓の保存先: 開いているフォルダの先頭（Vault の一番上のフォルダ）。1 つも開いていなければ None
    pub fn capture_target(&self) -> Option<crate::capture::Target> {
        self.roots.first().map(|r| crate::capture::Target {
            folder: r.name.clone(),
            dir: r.dir.clone(),
        })
    }

    /// トレイのアイコンとホットキーを片付ける（終わる前に呼ぶ）
    pub fn quit_resident(&mut self) {
        self.resident = None;
    }
}
