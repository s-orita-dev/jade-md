//! AI 向けの書式ガイドを置く（Electron 版の renderer/vault.js の placeAiGuide）。
//! - ルートの行の右クリック →「AI 向けの書式ガイドを置く（AGENTS.md）」
//! - コマンドパレットの「AI 向けの書式ガイドをフォルダに置く（AGENTS.md）」: 開いているメモのルート（無ければ最初のルート）
//! - AGENTS.md が既にあれば、置き換えてよいか確かめる。CLAUDE.md は既にあれば触らない

use super::*;
use crate::ai_guide;
use crate::i18n::{tf, tr};

impl JadeApp {
    /// コマンドパレットから: 開いているメモのルート（無ければ最初のルート）に置く
    pub(super) fn place_ai_guide_here(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let from_doc = self
            .doc
            .as_ref()
            .and_then(|d| self.memo_of(d))
            .map(|m| m.folder.split('/').next().unwrap_or_default().to_owned());
        let Some(root) = from_doc.or_else(|| self.roots.first().map(|r| r.name.clone())) else {
            // Electron 版の vault.js 200 行と同じ文
            self.notify(tr("メモを置くフォルダを開いてから、もう一度試してください。").into());
            cx.notify();
            return;
        };
        self.place_ai_guide(root, window, cx);
    }

    /// ルート `root`（ルートの名前）の直下に AGENTS.md・CLAUDE.md を置く
    pub(super) fn place_ai_guide(
        &mut self,
        root: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(dir) = self.real_path(&root) else {
            return;
        };
        match ai_guide::place(&dir, false) {
            Ok(placed) if !placed.agents => {
                // 既にある AGENTS.md を置き換えてよいか確かめる
                // Electron 版の vault.js 204・205 行と同じ文とボタン
                let answer = self.ask(
                    tf!(
                        "「{root}」には AGENTS.md が既にあります。
Jade の書式ガイドで置き換えますか？（今の内容は失われます）",
                        root = root
                    ),
                    &[tr("置き換える"), tr("キャンセル")],
                    true,
                    window,
                    cx,
                );
                cx.spawn(async move |this, cx| {
                    if let Ok(0) = answer.await {
                        let r = ai_guide::place(&dir, true);
                        let _ = this.update(cx, |this, cx| this.ai_guide_done(&root, r, cx));
                    }
                })
                .detach();
            }
            r => self.ai_guide_done(&root, r, cx),
        }
    }

    /// 置いた結果を知らせる
    fn ai_guide_done(
        &mut self,
        root: &str,
        r: Result<ai_guide::Placed, String>,
        cx: &mut Context<Self>,
    ) {
        self.notify(match r {
            Ok(p) => {
                let claude = if p.claude {
                    tr("・CLAUDE.md")
                } else {
                    tr("（CLAUDE.md は既にあるので、そのままにしました。Claude に読ませるには「@AGENTS.md」の 1 行を書き足してください）")
                };
                tf!(
                    "「{root}」に AGENTS.md{claude}を置きました。Claude・Codex にこのフォルダで作業させると、Jade の書式でメモを書きます",
                    root = root,
                    claude = claude
                )
            }
            // vault.js 211 行と同じ文
            Err(e) => tf!("書式ガイドを置けませんでした。\n{e}", e = e),
        });
        cx.notify();
    }
}
