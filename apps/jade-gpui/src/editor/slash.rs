//! `/` コマンド（行頭か空白の後で `/` と打つと、書式の一覧を出す）。Electron 版の renderer/slash.js と同じ考え方。
//! 一覧は Electron 版の COMMANDS（renderer/format.js）のうち、GPUI 版で使えるものを同じ順に並べる

use super::lists::LineFormat;
use crate::i18n::n_;
use crate::icons::Icon;

/// 選んだときにすること
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlashAction {
    /// 選んだ文字を記号で囲む（選んでいなければ記号を 2 つ入れる）
    Wrap(&'static str),
    Link,
    Line(LineFormat),
    Quote,
    /// コードブロック（``` の後ろに書く言語。空なら書かない）
    CodeBlock(&'static str),
    /// `[[` を入れて、メモ名の補完を出す
    WikiLink,
    /// ファイルを選んで、そのファイルへのリンクを入れる
    FileLinks,
    Table,
    Rule,
    /// 画像ファイルを選んで、メモの画像として入れる
    Image,
    Date,
    Var,
}

pub struct SlashCommand {
    /// 一覧に出す名前
    pub label: &'static str,
    /// ショートカットキー（一覧の右に出す）
    pub key: &'static str,
    /// 絞り込みに使う別名（空白区切り）
    pub keys: &'static str,
    pub action: SlashAction,
}

const fn cmd(
    label: &'static str,
    key: &'static str,
    keys: &'static str,
    action: SlashAction,
) -> SlashCommand {
    SlashCommand {
        label,
        key,
        keys,
        action,
    }
}

pub const COMMANDS: &[SlashCommand] = &[
    cmd(
        n_("太字"),
        "Ctrl+B",
        "bold b futoji",
        SlashAction::Wrap("**"),
    ),
    cmd(
        n_("斜体"),
        "Ctrl+I",
        "italic i shatai",
        SlashAction::Wrap("*"),
    ),
    cmd(
        n_("太字＋斜体"),
        "",
        "bold italic",
        SlashAction::Wrap("***"),
    ),
    cmd(
        n_("取り消し線"),
        "Ctrl+Shift+X",
        "strike torikeshi",
        SlashAction::Wrap("~~"),
    ),
    cmd(
        n_("インラインコード"),
        "Ctrl+E",
        "code inline",
        SlashAction::Wrap("`"),
    ),
    cmd(n_("リンク"), "Ctrl+K", "link url rinku", SlashAction::Link),
    cmd(
        n_("見出し1"),
        "Ctrl+Alt+1",
        "h1 heading midashi",
        SlashAction::Line(LineFormat::Heading(1)),
    ),
    cmd(
        n_("見出し2"),
        "Ctrl+Alt+2",
        "h2 heading midashi",
        SlashAction::Line(LineFormat::Heading(2)),
    ),
    cmd(
        n_("見出し3"),
        "Ctrl+Alt+3",
        "h3 heading midashi",
        SlashAction::Line(LineFormat::Heading(3)),
    ),
    cmd(
        n_("見出し4"),
        "Ctrl+Alt+4",
        "h4 heading midashi",
        SlashAction::Line(LineFormat::Heading(4)),
    ),
    cmd(
        n_("箇条書き"),
        "Ctrl+Shift+8",
        "ul list bullet kajou",
        SlashAction::Line(LineFormat::Bullet),
    ),
    cmd(
        n_("番号付きリスト"),
        "Ctrl+Shift+7",
        "ol number list bangou",
        SlashAction::Line(LineFormat::Numbered),
    ),
    cmd(
        n_("チェックリスト"),
        "Ctrl+Shift+9",
        "task todo check",
        SlashAction::Line(LineFormat::Check),
    ),
    cmd(n_("引用"), "", "quote inyou", SlashAction::Quote),
    cmd(
        n_("コードブロック"),
        "",
        "code block codeblock",
        SlashAction::CodeBlock(""),
    ),
    cmd(
        n_("メモへのリンク [[ ]]"),
        "",
        "wiki memo link rinku",
        SlashAction::WikiLink,
    ),
    cmd(
        n_("ファイルへのリンク…"),
        "",
        "file link fairu",
        SlashAction::FileLinks,
    ),
    cmd(n_("表"), "", "table hyou", SlashAction::Table),
    cmd(n_("区切り線"), "", "hr line kugiri", SlashAction::Rule),
    cmd(n_("画像"), "", "image img gazou", SlashAction::Image),
    cmd(n_("今日の日付"), "", "date today hiduke", SlashAction::Date),
    cmd(n_("変数 {{名前}}"), "", "var hensuu", SlashAction::Var),
    // コードブロックの言語別（Electron 版の CODE_LANGS と同じ順）
    cmd(
        n_("コードブロック（SQL）"),
        "",
        "code sql sql",
        SlashAction::CodeBlock("sql"),
    ),
    cmd(
        n_("コードブロック（Bash）"),
        "",
        "code bash bash",
        SlashAction::CodeBlock("bash"),
    ),
    cmd(
        n_("コードブロック（PowerShell）"),
        "",
        "code powershell powershell",
        SlashAction::CodeBlock("powershell"),
    ),
    cmd(
        n_("コードブロック（JSON）"),
        "",
        "code json json",
        SlashAction::CodeBlock("json"),
    ),
    cmd(
        n_("コードブロック（JavaScript）"),
        "",
        "code js javascript",
        SlashAction::CodeBlock("js"),
    ),
    cmd(
        n_("コードブロック（TypeScript）"),
        "",
        "code ts typescript",
        SlashAction::CodeBlock("ts"),
    ),
    cmd(
        n_("コードブロック（Python）"),
        "",
        "code python python",
        SlashAction::CodeBlock("python"),
    ),
    cmd(
        n_("コードブロック（YAML）"),
        "",
        "code yaml yaml",
        SlashAction::CodeBlock("yaml"),
    ),
    cmd(
        n_("コードブロック（HTML）"),
        "",
        "code html html",
        SlashAction::CodeBlock("html"),
    ),
    cmd(
        n_("コードブロック（CSS）"),
        "",
        "code css css",
        SlashAction::CodeBlock("css"),
    ),
    cmd(
        n_("コードブロック（XML）"),
        "",
        "code xml xml",
        SlashAction::CodeBlock("xml"),
    ),
    cmd(
        n_("コードブロック（Java）"),
        "",
        "code java java",
        SlashAction::CodeBlock("java"),
    ),
    cmd(
        n_("コードブロック（C#）"),
        "",
        "code csharp c#",
        SlashAction::CodeBlock("csharp"),
    ),
    cmd(
        n_("コードブロック（Go）"),
        "",
        "code go go",
        SlashAction::CodeBlock("go"),
    ),
    cmd(
        n_("コードブロック（Rust）"),
        "",
        "code rust rust",
        SlashAction::CodeBlock("rust"),
    ),
    cmd(
        n_("コードブロック（C++）"),
        "",
        "code cpp c++",
        SlashAction::CodeBlock("cpp"),
    ),
    cmd(
        n_("コードブロック（VB）"),
        "",
        "code vb vb",
        SlashAction::CodeBlock("vb"),
    ),
    cmd(
        n_("コードブロック（Dockerfile）"),
        "",
        "code dockerfile dockerfile",
        SlashAction::CodeBlock("dockerfile"),
    ),
    cmd(
        n_("コードブロック（INI）"),
        "",
        "code ini ini",
        SlashAction::CodeBlock("ini"),
    ),
    cmd(
        n_("コードブロック（TOML）"),
        "",
        "code toml toml",
        SlashAction::CodeBlock("toml"),
    ),
    cmd(
        n_("コードブロック（Diff）"),
        "",
        "code diff diff",
        SlashAction::CodeBlock("diff"),
    ),
];

impl SlashAction {
    /// 一覧の名前の前に出すアイコン（format.js の COMMANDS の icon。言語別のコードブロックは code）
    pub fn icon(&self) -> Icon {
        match self {
            Self::Wrap("**") => Icon::Bold,
            Self::Wrap("*") => Icon::Italic,
            Self::Wrap("***") => Icon::BoldItalic,
            Self::Wrap("~~") => Icon::Strike,
            Self::Wrap(_) | Self::CodeBlock(_) => Icon::Code,
            Self::Link => Icon::Link,
            Self::Line(LineFormat::Heading(_)) => Icon::Heading,
            Self::Line(LineFormat::Bullet) => Icon::List,
            Self::Line(LineFormat::Numbered) => Icon::ListOl,
            Self::Line(LineFormat::Check) => Icon::CheckSquare,
            Self::Quote => Icon::Quote,
            Self::WikiLink => Icon::File,
            Self::Table => Icon::Table,
            Self::Rule => Icon::Minus,
            Self::FileLinks => Icon::Paperclip,
            Self::Image => Icon::Image,
            Self::Date => Icon::Calendar,
            Self::Var => Icon::Braces,
        }
    }
}

/// カーソルの前の文字（同じ行）が `/検索語` で終わっていれば、`/` の位置と検索語。
/// `/` の前は行頭か空白。検索語に空白と `/` は含まない（パスを打っているとき）
pub fn slash_query(before: &str) -> Option<(usize, &str)> {
    let slash = before.rfind('/')?;
    let query = &before[slash + 1..];
    if query.contains(char::is_whitespace) {
        return None;
    }
    let prev = before[..slash].chars().next_back();
    prev.is_none_or(char::is_whitespace)
        .then_some((slash, query))
}

/// 検索語に合うコマンド（COMMANDS の添字）。名前・別名の語の前方一致を先に、
/// 次に名前の一部に含むもの。それぞれの中は一覧の順（Electron 版の slashMatches と同じ）。
/// 英語の画面では、その後に日本語の名前の前方一致・一部に含むもの（日本語を打つ人が英語の画面で使うとき。
/// 日本語の画面では引かないので、並びと手間は変わらない）
pub fn slash_matches(query: &str) -> Vec<usize> {
    slash_matches_in(jade_core::i18n::lang(), query)
}

fn slash_matches_in(lang: crate::i18n::Lang, query: &str) -> Vec<usize> {
    let q = query.to_lowercase();
    let mut prefix = Vec::new();
    let mut contains = Vec::new();
    let (mut ja_prefix, mut ja_contains) = (Vec::new(), Vec::new());
    for (i, c) in COMMANDS.iter().enumerate() {
        // 英語の画面では英語の名前で絞り込む（パレットと同じ。palette.rs の consider に tr(entry.label) を渡す）
        let label = crate::i18n::tr_in(lang, c.label).to_lowercase();
        let starts = label.starts_with(&q)
            || c.keys
                .split_whitespace()
                .any(|w| w.to_lowercase().starts_with(&q));
        if starts {
            prefix.push(i);
        } else if label.contains(&q) {
            contains.push(i);
        } else if lang != crate::i18n::Lang::Ja {
            // 日本語の名前は、英語の名前・別名に当たらなかったときだけ見る（英語の当たりを先に並べる）
            let ja = c.label.to_lowercase();
            if ja.starts_with(&q) {
                ja_prefix.push(i);
            } else if ja.contains(&q) {
                ja_contains.push(i);
            }
        }
    }
    prefix.extend(contains);
    prefix.extend(ja_prefix);
    prefix.extend(ja_contains);
    prefix
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn query_after_line_start_or_space() {
        assert_eq!(slash_query("/"), Some((0, "")));
        assert_eq!(slash_query("メモ /h2"), Some((7, "h2")));
        // パス・URL・単語の途中では出さない
        assert_eq!(slash_query("C:/Users"), None);
        assert_eq!(slash_query("/etc/hosts"), None);
        assert_eq!(slash_query("a/b"), None);
        assert_eq!(slash_query("/h2 x"), None);
    }

    /// 英語の画面でも、日本語の名前（「表」「見出し」）を打てば当たる。英語の名前・別名の当たりを先に並べる（段 B のレビューの指摘 3）
    #[test]
    fn 英語の画面でも日本語の名前で当たる() {
        use crate::i18n::Lang;
        let labels = |q: &str| -> Vec<&str> {
            slash_matches_in(Lang::En, q)
                .into_iter()
                .map(|i| COMMANDS[i].label)
                .collect()
        };
        assert_eq!(labels("表"), vec!["表"]);
        assert_eq!(
            labels("見出し"),
            vec!["見出し1", "見出し2", "見出し3", "見出し4"]
        );
        // 英語の名前の前方一致が先（Table は英語の名前、hyou は別名）
        assert_eq!(labels("table").first(), Some(&"表"));
        assert_eq!(labels("hyou"), vec!["表"]);
        // 日本語の画面は今のまま（日本語の名前と別名だけ）
        assert_eq!(slash_matches_in(Lang::Ja, "表"), slash_matches("表"));
    }

    #[test]
    fn matches_prefix_first() {
        let labels = |q: &str| -> Vec<&str> {
            slash_matches(q)
                .into_iter()
                .map(|i| COMMANDS[i].label)
                .collect()
        };
        assert_eq!(labels("h2"), vec!["見出し2"]);
        assert_eq!(labels("表"), vec!["表"]);
        // 「出し」は名前の一部にだけ当たる
        assert_eq!(
            labels("出し"),
            vec!["見出し1", "見出し2", "見出し3", "見出し4"]
        );
        assert_eq!(slash_matches("").len(), COMMANDS.len());
        assert!(slash_matches("etc").is_empty());
        // コードブロックの言語別
        assert_eq!(labels("sql"), vec!["コードブロック（SQL）"]);
        assert_eq!(labels("ps").len(), 0);
        assert!(labels("powershell").contains(&"コードブロック（PowerShell）"));
        // todo はチェックリストの別名
        assert_eq!(labels("todo"), vec!["チェックリスト"]);
        // 挿入の「ファイルへのリンク…」「画像」も / で出す（format.js 303・306 行。slash: false ではない）
        assert_eq!(labels("gazou"), vec!["画像"]);
        assert_eq!(labels("img"), vec!["画像"]);
        assert!(labels("fairu").contains(&"ファイルへのリンク…"));
    }

    /// / の一覧のアイコンは、書式の帯の同じ名前の項目と同じ（どちらも format.js の COMMANDS の icon）
    #[test]
    fn icons_match_format_bar() {
        use super::super::format_bar::{BarMenu, INLINE, menu_items};
        let bar: Vec<(&str, &str)> = INLINE
            .iter()
            .map(|(icon, label, _, _)| (*label, icon.name()))
            .chain(
                [BarMenu::Block, BarMenu::Insert]
                    .into_iter()
                    .flat_map(menu_items)
                    .map(|(icon, label, _)| {
                        (label.split('　').next().unwrap_or(label), icon.name())
                    }),
            )
            .collect();
        let mut checked = 0;
        for c in COMMANDS {
            if let Some((_, name)) = bar.iter().find(|(l, _)| *l == c.label) {
                assert_eq!(c.action.icon().name(), *name, "{}", c.label);
                checked += 1;
            }
        }
        // 言語別のコードブロック以外は帯にもある（帯だけにあるのは、format.js で slash: false の「装飾を解除」）
        assert_eq!(checked, 22);
        assert_eq!(
            find("コードブロック（SQL）").action.icon().name(),
            Icon::Code.name()
        );
    }

    fn find(label: &str) -> &'static SlashCommand {
        COMMANDS.iter().find(|c| c.label == label).unwrap()
    }
}
