//! ヘルプ（F1）。Electron 版の help.js と同じく、help.md をメモと同じ描き方で、閲覧専用のタブに出す。
//! 開き方: F1・コマンドパレットの「ヘルプを開く」・ようこそ画面の「使い方を見る」。
//! ヘルプの編集欄は 1 つだけ作り、閉じても残す（もう一度開くと同じタブになる）

use super::*;

/// ヘルプの本文（Electron 版の renderer/help.md をもとに、GPUI 版の動きに合わせて書き直したもの）
const HELP_TEXT: &str = include_str!("../../assets/help.md");

// ヘルプのタブの名前（編集欄の側で決める。editor::HELP_KEY）
use crate::editor::HELP_KEY;

pub(crate) fn is_help(file: &str) -> bool {
    file == HELP_KEY
}

impl JadeApp {
    /// F1: ヘルプのタブを開く（もう一方のペインで開いていれば、そちらへ移る）
    pub(super) fn open_help(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let editor = self.help_editor(cx);
        if self.pane_of_file(HELP_KEY, cx) == Some(true) {
            self.switch_pane(cx);
        }
        window.focus(&editor.focus_handle(cx));
        self.activate_tab(editor, cx);
        self.focus_doc = true;
        cx.notify();
    }

    /// ヘルプの編集欄（1 つだけ。無ければ作る）
    pub(super) fn help_editor(&mut self, cx: &mut Context<Self>) -> Entity<Editor> {
        match self.editors.get(HELP_KEY) {
            Some(open) => open.editor.clone(),
            None => self.create_help_editor(cx),
        }
    }

    fn create_help_editor(&mut self, cx: &mut Context<Self>) -> Entity<Editor> {
        let init = EditorInit {
            file: HELP_KEY.into(),
            path: PathBuf::from(HELP_KEY),
            folder: String::new(),
            is_new: false,
            // 改行は LF にそろえる（help.md を CRLF で取り出しても、行の数え方が変わらないように）
            body: HELP_TEXT.replace("\r\n", "\n"),
            raw_frontmatter: None,
            updated_ms: 0.0,
            readonly: true,
            link_exists: Rc::new(|_: &str| false),
            heading_source: Rc::new(|_: &str| Vec::new()),
            zoom: self.cur_zoom(),
        };
        // コピーは、記号を除いた見た目どおりの文字にする（help.js 30 行）
        let editor = cx.new(|cx| {
            let mut e = Editor::new(init, cx);
            e.set_copy_shown();
            e
        });
        let subscription = cx.subscribe(&editor, |this, editor, event: &EditorEvent, cx| {
            this.on_editor_event(editor, event, cx)
        });
        self.editors.insert(
            HELP_KEY.into(),
            OpenEditor {
                editor: editor.clone(),
                _subscription: subscription,
            },
        );
        editor
    }
}

#[cfg(test)]
mod tests {
    //! ヘルプの「ショートカット」の表と、コードのキーの割り当てを照らし合わせる。
    //! 割り当ては `bind_keys` の中の `KeyBinding::new("…")`・`shifted_symbol_key("…")` を読む
    //! （GPUI の App を作らずに、登録するキーの文字をそのまま比べるため）

    use std::collections::BTreeSet;

    use regex::Regex;

    use super::HELP_TEXT;

    /// キーを割り当てるソース（main.rs の bind_keys で登録するもの）
    const SOURCES: [&str; 4] = [
        include_str!("mod.rs"),
        include_str!("../editor/mod.rs"),
        include_str!("../capture.rs"),
        include_str!("../text_input.rs"),
    ];

    /// GPUI のキーの書き方（`ctrl-shift-p`・`ctrl--`）を、修飾キーを並べ替えた形にする
    fn norm_gpui(s: &str) -> String {
        // ソースの文字列のまま読むので、`"ctrl-\\"` の `\\` を 1 文字に戻す
        let s = &s.replace("\\\\", "\\");
        let (mods, key) = match s.strip_suffix("--") {
            Some(m) => (m, "-"),
            None => s.rsplit_once('-').unwrap_or(("", s)),
        };
        join(mods.split('-').filter(|m| !m.is_empty()), key)
    }

    /// ヘルプのキーの書き方（`Ctrl+Shift+P`・`Alt+←`）を、norm_gpui と同じ形にする。
    /// キーでないもの（`@`・`Alt+クリック` などのマウスの操作）は None
    fn norm_help(s: &str) -> Option<String> {
        // 「Ctrl++」は「+」のキー（末尾の + を区切りと読まない）
        let (mods, key) = match s.strip_suffix("++") {
            Some(m) => (m, "+"),
            None => s.rsplit_once('+').unwrap_or(("", s)),
        };
        let key = match key {
            "←" => "left".to_string(),
            "→" => "right".to_string(),
            "↑" => "up".to_string(),
            "↓" => "down".to_string(),
            "Esc" => "escape".to_string(),
            "Enter" | "Tab" | "Space" | "PageDown" | "PageUp" => key.to_lowercase(),
            k if k.len() >= 2 && k.starts_with('F') && k[1..].parse::<u8>().is_ok() => {
                k.to_lowercase()
            }
            k if !mods.is_empty() && k.chars().count() == 1 => k.to_lowercase(),
            _ => return None,
        };
        let mods = mods.split('+').filter(|m| !m.is_empty()).map(|m| match m {
            "Ctrl" | "CommandOrControl" => "ctrl",
            "Shift" => "shift",
            "Alt" => "alt",
            other => panic!("知らない修飾キー: {other}（{s}）"),
        });
        Some(join(mods, &key))
    }

    fn join<'a>(mods: impl Iterator<Item = &'a str>, key: &str) -> String {
        let mut mods: Vec<&str> = mods.collect();
        mods.sort_unstable();
        mods.push(key);
        mods.join("-")
    }

    /// ヘルプの「## ショートカット」の節の、見出しが「キー」の表に書いたキー（`A` 〜 `B` の間も足す）
    fn help_keys() -> BTreeSet<String> {
        let section = HELP_TEXT
            .split("\n## ")
            .find(|s| s.starts_with("ショートカット"))
            .expect("ショートカットの節がある");
        let tick = Regex::new(r"`([^`]+)`").unwrap();
        let range = Regex::new(r"`([^`]*?)(\d)` 〜 `([^`]*?)(\d)`").unwrap();
        let mut keys = BTreeSet::new();
        let mut in_key_table = false;
        for line in section.lines() {
            if !line.starts_with('|') {
                in_key_table = false;
                continue;
            }
            if line.starts_with("| キー |") {
                in_key_table = true;
                continue;
            }
            if !in_key_table {
                continue;
            }
            for c in tick.captures_iter(line) {
                keys.extend(norm_help(&c[1]));
            }
            for c in range.captures_iter(line) {
                assert_eq!(&c[1], &c[3], "範囲の両端は同じ修飾キー: {line}");
                let (from, to): (u8, u8) = (c[2].parse().unwrap(), c[4].parse().unwrap());
                for n in from..=to {
                    keys.extend(norm_help(&format!("{}{n}", &c[1])));
                }
            }
        }
        keys
    }

    /// コードで割り当てたキー（どのアプリの上でも効く呼び出しのキーの既定値も含める）
    fn bound_keys() -> BTreeSet<String> {
        let re = Regex::new(r#"(?:KeyBinding::new|shifted_symbol_key)\(\s*"([^"]+)""#).unwrap();
        let mut keys: BTreeSet<String> = SOURCES
            .iter()
            .flat_map(|src| re.captures_iter(src).map(|c| norm_gpui(&c[1])))
            .collect();
        for hotkey in [
            crate::prefs::DEFAULT_HOTKEY,
            crate::prefs::DEFAULT_CAPTURE_HOTKEY,
        ] {
            keys.extend(norm_help(hotkey));
        }
        keys
    }

    #[test]
    fn キーの書き方をそろえる() {
        assert_eq!(norm_gpui("ctrl-shift-p"), "ctrl-shift-p");
        assert_eq!(norm_gpui("shift-alt-up"), "alt-shift-up");
        assert_eq!(norm_gpui("ctrl--"), "ctrl--");
        assert_eq!(norm_gpui("f1"), "f1");
        assert_eq!(norm_gpui(r"ctrl-\\"), r"ctrl-\");
        assert_eq!(norm_help("Shift+Alt+↑").as_deref(), Some("alt-shift-up"));
        assert_eq!(norm_help("Ctrl+-").as_deref(), Some("ctrl--"));
        assert_eq!(norm_help("Ctrl+\\").as_deref(), Some("ctrl-\\"));
        assert_eq!(norm_help("F5").as_deref(), Some("f5"));
        assert_eq!(norm_help("Alt+クリック"), None);
        assert_eq!(norm_help("@"), None);
    }

    #[test]
    fn ヘルプに書いたキーはすべて割り当てがある() {
        let bound = bound_keys();
        let missing: Vec<_> = help_keys().difference(&bound).cloned().collect();
        assert!(
            missing.is_empty(),
            "ヘルプにあってコードに無いキー: {missing:?}"
        );
    }

    #[test]
    fn アプリ全体のキーはすべてヘルプに書いてある() {
        let re = Regex::new(r#"KeyBinding::new\("([^"]+)",\s*\w+,\s*None\)"#).unwrap();
        let help = help_keys();
        let missing: Vec<_> = re
            .captures_iter(SOURCES[0])
            .map(|c| norm_gpui(&c[1]))
            .filter(|k| !help.contains(k))
            .collect();
        assert!(
            missing.is_empty(),
            "コードにあってヘルプに無いキー: {missing:?}"
        );
    }
}
