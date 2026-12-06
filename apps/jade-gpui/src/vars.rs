//! 変数付きコピー（Electron 版の vars.js。GPUI に依存しない部分）。
//! コピーする文字に `{{変数}}` があれば値を聞き、値を埋めた文字をコピーする。
//! - 書き方: `{{名前}}`・`{{名前=既定値}}`・`{{名前:A|B|C}}`（選択肢。表の中では `,` でも区切れる）
//! - 名前に使えるのは英数字・日本語・`_`・`-`。`{{ .Values.x }}` のような空白・ドットを含むもの（テンプレートの記法）は変数にしない
//! - 最後に入れた値は変数名ごとに覚え（ui-state.json）、次回の初期値にする。パスワードなどの変数は覚えない

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::sync::LazyLock;

use regex::Regex;

static VAR_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"\{\{([A-Za-z0-9_\u{3040}-\u{30ff}\u{3400}-\u{9fff}\u{ff66}-\u{ff9f}-]+)(?:=([^{}\n]*)|:([^{}\n]*))?\}\}",
    )
    .expect("固定の正規表現")
});

/// 変数
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Var {
    pub name: String,
    /// 既定値（無ければ空）
    pub default: String,
    /// 選択肢（無ければ空）
    pub choices: Vec<String>,
}

/// 文字の中の変数の位置（バイト。本文では強調色の札で目立たせる。style.css 816 行の .cm-var）
pub fn var_ranges(text: &str) -> Vec<std::ops::Range<usize>> {
    VAR_RE.find_iter(text).map(|m| m.range()).collect()
}

/// 文字に変数があるか
pub fn has_vars(text: &str) -> bool {
    VAR_RE.is_match(text)
}

/// 文字の中の変数（出てくる順・重複なし。同じ名前の既定値・選択肢は最初に書いたもの）
pub fn parse_vars(text: &str) -> Vec<Var> {
    let mut out: Vec<Var> = Vec::new();
    for c in VAR_RE.captures_iter(text) {
        let name = c[1].to_owned();
        let i = match out.iter().position(|v| v.name == name) {
            Some(i) => i,
            None => {
                out.push(Var {
                    name,
                    default: String::new(),
                    choices: Vec::new(),
                });
                out.len() - 1
            }
        };
        let v = &mut out[i];
        if let Some(d) = c.get(2)
            && v.default.is_empty()
        {
            v.default = d.as_str().trim().to_owned();
        }
        if let Some(list) = c.get(3)
            && v.choices.is_empty()
        {
            v.choices = list
                .as_str()
                .split(['|', ','])
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .collect();
        }
    }
    out
}

/// 変数を値で埋める（値が空の変数は `{{名前}}` のまま残す）。`mask` が真の変数は ●●●● にする（見本の表示用）
pub fn fill(text: &str, value: impl Fn(&str) -> String, mask: impl Fn(&str) -> bool) -> String {
    VAR_RE
        .replace_all(text, |c: &regex::Captures| {
            let name = &c[1];
            match value(name) {
                v if v.is_empty() => format!("{{{{{name}}}}}"),
                _ if mask(name) => "●●●●".to_owned(),
                v => v,
            }
        })
        .into_owned()
}

/// 覚えない変数（パスワードなど。入力も伏せ字にする）
pub fn is_secret(name: &str) -> bool {
    crate::secrets::is_secret_key(name)
}

thread_local! {
    /// 最後に入れた値（変数名 → 値）。アプリの起動時に ui-state.json から読み、画面の状態と一緒に書く
    static REMEMBERED: RefCell<BTreeMap<String, String>> = RefCell::default();
}

/// 覚えている値をまとめて入れる（起動時）
pub fn set_remembered(values: BTreeMap<String, String>) {
    REMEMBERED.with(|r| *r.borrow_mut() = values);
}

/// 覚えている値のすべて（画面の状態を書くとき）
pub fn remembered_all() -> BTreeMap<String, String> {
    REMEMBERED.with(|r| r.borrow().clone())
}

/// 前回の値（パスワードなどは覚えない）
pub fn remembered(name: &str) -> String {
    if is_secret(name) {
        return String::new();
    }
    REMEMBERED.with(|r| r.borrow().get(name).cloned().unwrap_or_default())
}

/// 入れた値を覚える（空・パスワードなどは覚えない）
pub fn remember(values: &[(String, String)]) {
    REMEMBERED.with(|r| {
        let mut r = r.borrow_mut();
        for (name, value) in values {
            if !value.is_empty() && !is_secret(name) {
                r.insert(name.clone(), value.clone());
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_vars() {
        let t =
            "ssh {{user=admin}}@{{host}} -p {{port:22,2222}} {{host=x}} {{ .Values.x }} {{a b}}";
        assert!(has_vars(t));
        let v = parse_vars(t);
        assert_eq!(
            v,
            vec![
                Var {
                    name: "user".into(),
                    default: "admin".into(),
                    choices: vec![]
                },
                // 2 回目の既定値は、最初が空なので使う
                Var {
                    name: "host".into(),
                    default: "x".into(),
                    choices: vec![]
                },
                Var {
                    name: "port".into(),
                    default: String::new(),
                    choices: vec!["22".into(), "2222".into()]
                },
            ]
        );
        assert!(!has_vars("{{ .Values.x }} {{a b}}"));
        assert_eq!(
            parse_vars("{{環境:本番|検証}}")[0].choices,
            ["本番", "検証"]
        );
    }

    #[test]
    fn fills_values() {
        let t = "{{user=admin}}@{{host}} pw={{password}}";
        let value = |n: &str| match n {
            "user" => "root".into(),
            "password" => "p@ss".into(),
            _ => String::new(),
        };
        assert_eq!(fill(t, value, |_| false), "root@{{host}} pw=p@ss");
        assert_eq!(fill(t, value, is_secret), "root@{{host}} pw=●●●●");
    }

    #[test]
    fn remembers_except_secrets() {
        set_remembered(BTreeMap::new());
        remember(&[
            ("host".into(), "srv1".into()),
            ("password".into(), "x".into()),
            ("empty".into(), String::new()),
        ]);
        assert_eq!(remembered("host"), "srv1");
        assert_eq!(remembered("password"), "");
        assert_eq!(remembered_all().len(), 1);
    }
}
