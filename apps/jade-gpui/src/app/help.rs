//! ヘルプ（F1）。Electron 版の help.js と同じく、help.md をメモと同じ描き方で、閲覧専用のタブに出す。
//! 開き方: F1・コマンドパレットの「ヘルプを開く」・ようこそ画面の「使い方を見る」。
//! ヘルプの編集欄は 1 つだけ作り、閉じても残す（もう一度開くと同じタブになる）

use super::*;

/// ヘルプの本文（Electron 版の renderer/help.md をもとに、GPUI 版の動きに合わせて書き直したもの）
const HELP_TEXT: &str = include_str!("../../assets/help.md");

/// 英語のヘルプの本文（help.md と同じ章立てで訳したもの。docs/i18n.md の「ヘルプと書式ガイド」）
const HELP_TEXT_EN: &str = include_str!("../../assets/help.en.md");

/// 言語 `lang` のヘルプの本文
pub(super) fn help_text(lang: crate::i18n::Lang) -> &'static str {
    match lang {
        crate::i18n::Lang::Ja => HELP_TEXT,
        crate::i18n::Lang::En => HELP_TEXT_EN,
    }
}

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

    /// 画面の言語が替わったとき、開いているヘルプをその言語の版に入れ替える。
    /// ヘルプの編集欄は閉じても残して使い回すので、替えないと前の言語のヘルプが出続ける（閲覧専用なので、未保存の変更は無い）
    pub(super) fn reload_help_lang(&mut self, cx: &mut Context<Self>) {
        let Some(open) = self.editors.get(HELP_KEY) else {
            return;
        };
        let body = help_text(jade_core::i18n::lang()).replace("\r\n", "\n");
        open.editor.update(cx, |e, cx| {
            e.reload_from_disk(&body, None, 0.0, std::time::Instant::now(), cx);
        });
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
            body: help_text(jade_core::i18n::lang()).replace("\r\n", "\n"),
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

    use super::{HELP_TEXT, help_text};
    use crate::doc_parity::{japanese_in_prose, outline};
    use crate::i18n::Lang;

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

    /// ヘルプの「## ショートカット」（英語は「## Keyboard shortcuts」）の節の、見出しが「キー」（Key）の表に書いたキー
    /// （`A` 〜 `B`・`A`–`B` の間も足す）
    fn help_keys(lang: Lang) -> BTreeSet<String> {
        let (section, header) = match lang {
            Lang::Ja => ("ショートカット", "| キー |"),
            Lang::En => ("Keyboard shortcuts", "| Key |"),
        };
        let section = help_text(lang)
            .split("\n## ")
            .find(|s| s.starts_with(section))
            .expect("ショートカットの節がある");
        let tick = Regex::new(r"`([^`]+)`").unwrap();
        let range = Regex::new(r"`([^`]*?)(\d)` ?(?:〜|–) ?`([^`]*?)(\d)`").unwrap();
        let mut keys = BTreeSet::new();
        let mut in_key_table = false;
        for line in section.lines() {
            if !line.starts_with('|') {
                in_key_table = false;
                continue;
            }
            if line.starts_with(header) {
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
        for lang in [Lang::Ja, Lang::En] {
            let missing: Vec<_> = help_keys(lang).difference(&bound).cloned().collect();
            assert!(
                missing.is_empty(),
                "{lang:?} のヘルプにあってコードに無いキー: {missing:?}"
            );
        }
    }

    #[test]
    fn アプリ全体のキーはすべてヘルプに書いてある() {
        let re = Regex::new(r#"KeyBinding::new\("([^"]+)",\s*\w+,\s*None\)"#).unwrap();
        for lang in [Lang::Ja, Lang::En] {
            let help = help_keys(lang);
            let missing: Vec<_> = re
                .captures_iter(SOURCES[0])
                .map(|c| norm_gpui(&c[1]))
                .filter(|k| !help.contains(k))
                .collect();
            assert!(
                missing.is_empty(),
                "コードにあって {lang:?} のヘルプに無いキー: {missing:?}"
            );
        }
    }

    // ---------- 英語のヘルプ（docs/i18n.md。英語の画面で F1 を押すと出す。そのまま外に出す文） ----------

    #[test]
    fn 日本語の画面のヘルプは今までの日本語の版() {
        assert_eq!(help_text(Lang::Ja), HELP_TEXT);
    }

    #[test]
    fn 英語のヘルプは地の文に日本語の字が無い() {
        let en = help_text(Lang::En);
        assert!(
            en.lines().next() == Some("# Jade reference"),
            "英語のヘルプの題が違う: {:?}",
            en.lines().next()
        );
        let ja = japanese_in_prose(en);
        assert!(
            ja.is_empty(),
            "英語のヘルプの地の文に日本語の字がある（行, 字）: {ja:?}"
        );
    }

    #[test]
    fn 英語のヘルプは日本語と同じ章立て_コードブロック_表_コールアウト() {
        let (ja, en) = (outline(help_text(Lang::Ja)), outline(help_text(Lang::En)));
        let first_diff = ja.iter().zip(&en).position(|(a, b)| a != b);
        assert_eq!(
            (ja.len(), first_diff),
            (en.len(), None),
            "骨組みが食い違う（日本語 {} 個・英語 {} 個。最初の食い違いの位置）",
            ja.len(),
            en.len()
        );
    }

    /// ヘルプが「」で名前を書いた画面の文（ボタン・メニュー・設定の項目）は、英語のヘルプでも、英語の画面に出る文のとおりに書く
    #[test]
    fn ヘルプが名前を書いた画面の文は_英語のヘルプでも画面の英語のとおり() {
        let en = help_text(Lang::En);
        let quoted = Regex::new(r"「([^「」]+)」").unwrap();
        let mut missing = Vec::new();
        for c in quoted.captures_iter(HELP_TEXT) {
            let name = c.get(1).unwrap().as_str();
            let name = name.trim_matches('*');
            let shown = crate::i18n::tr_in(Lang::En, name);
            if shown != name && !shown.contains('{') && !en.contains(shown) {
                missing.push(format!("「{name}」→ {shown}"));
            }
        }
        missing.dedup();
        assert!(
            missing.is_empty(),
            "英語のヘルプに、画面の英語のとおりに書いていない名前: {missing:#?}"
        );
    }
}
