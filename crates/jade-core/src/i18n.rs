//! 画面の文の言語（日本語・英語）と、英語の表を引く仕組み（docs/i18n.md）。
//!
//! - 日本語の文は、ソースにリテラルのまま書き、それを鍵にして英語を引く（gettext と同じ考え）。突き合わせの道具・E2E・
//!   単体テスト・Electron 版の出典のコメントが、ソースの日本語の文に頼っているため、鍵を名前に替えない。
//! - 日本語のときは、表を引かずに渡された文をそのまま返す（今と 1 バイトも違わない）。
//! - 英語の表は crate ごと・ソースのファイルごと（`<crate>/i18n/en/<src からの道>.tsv`）。build.rs が全部を
//!   `include_str!` で埋め込み、初めて英語を引くときに 1 回だけ読んで、鍵の順に並べる（後は二分探索。割り当て無し）。
//! - 言語はアプリ全体で 1 つ（この crate が持つ。jade-core のエラーの文も同じ言語で返すため）。決めるのはアプリの側
//!   （設定と Windows の表示言語。jade-gpui の i18n.rs）。
//! - 見落としは tools/i18n-check.mjs が止める（関門 ①）。

use std::fmt::{Display, Write as _};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU8, Ordering};

/// 画面の文の言語
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    Ja,
    En,
}

/// 今の言語（0: 日本語・1: 英語）。既定は日本語（テスト・napi・決める前の起動の途中は、今のままの日本語）
static LANG: AtomicU8 = AtomicU8::new(0);

/// 今の言語
pub fn lang() -> Lang {
    if LANG.load(Ordering::Relaxed) == 0 {
        Lang::Ja
    } else {
        Lang::En
    }
}

/// 日本語か（表を引かずに済むか）
#[inline]
pub fn is_ja() -> bool {
    LANG.load(Ordering::Relaxed) == 0
}

/// 言語を替える（アプリの起動と、設定を変えたとき）。替えた後に描く文から、その言語になる
pub fn set_lang(lang: Lang) {
    LANG.store(matches!(lang, Lang::En) as u8, Ordering::Relaxed);
}

/// 1 つの crate の英語の表。`sources` は（ファイルの道, 中身）の並び（build.rs が作る）
pub struct Table {
    sources: &'static [(&'static str, &'static str)],
    parsed: OnceLock<Vec<(String, String)>>,
}

impl Table {
    pub const fn new(sources: &'static [(&'static str, &'static str)]) -> Self {
        Self {
            sources,
            parsed: OnceLock::new(),
        }
    }

    /// 鍵の順に並べた（日本語, 英語）。読めない行は飛ばす（形は tools/i18n-check.mjs と単体テストが止める）。
    /// 同じ鍵が 2 つのファイルにあるときは、先のファイルの訳を使う（訳が違えば i18n-check が止める）
    fn rows(&self) -> &[(String, String)] {
        self.parsed.get_or_init(|| {
            let mut rows: Vec<(String, String)> = self
                .sources
                .iter()
                .flat_map(|(_, text)| parse_tsv(text).0)
                .collect();
            rows.sort_by(|a, b| a.0.cmp(&b.0));
            rows.dedup_by(|b, a| a.0 == b.0);
            rows
        })
    }

    /// 英語の訳（表に無ければ None）
    pub fn get(&'static self, ja: &str) -> Option<&'static str> {
        let rows = self.rows();
        rows.binary_search_by(|(k, _)| k.as_str().cmp(ja))
            .ok()
            .map(|i| rows[i].1.as_str())
    }

    /// その言語の文。表に無い文は日本語のまま返す（見落としは英語の E2E の「かな・漢字が残っていない」で見つかる）
    pub fn tr_in(&'static self, lang: Lang, ja: &'static str) -> &'static str {
        match lang {
            Lang::Ja => ja,
            Lang::En => self.get(ja).unwrap_or(ja),
        }
    }

    /// 今の言語の文
    #[inline]
    pub fn tr(&'static self, ja: &'static str) -> &'static str {
        if is_ja() {
            ja
        } else {
            self.tr_in(Lang::En, ja)
        }
    }

    /// 値を埋める文の英語（`tf!` の英語の側）。表に無ければ日本語の文に埋める
    pub fn format_en(&'static self, ja: &'static str, args: &[(&str, &dyn Display)]) -> String {
        fill(self.get(ja).unwrap_or(ja), args)
    }

    /// 表の全部の（日本語, 英語）（単体テストが、形を確かめるのに使う）
    pub fn entries(&'static self) -> impl Iterator<Item = (&'static str, &'static str)> {
        self.rows().iter().map(|(k, v)| (k.as_str(), v.as_str()))
    }

    /// 埋め込んだファイルの並び（単体テスト用）
    pub fn sources(&self) -> &'static [(&'static str, &'static str)] {
        self.sources
    }
}

/// 文脈の付いた鍵（日本語 + この字 + 文脈）の区切り。表では `\c` と書く
pub const CONTEXT_SEP: char = '\u{1}';

/// 表のファイル（1 行に「日本語<TAB>英語」。1 行目は見出し）を読む。（行, 読めなかった行の番号と訳）
pub fn parse_tsv(text: &str) -> (Vec<(String, String)>, Vec<String>) {
    let mut rows = Vec::new();
    let mut errors = Vec::new();
    for (i, line) in text.split('\n').enumerate() {
        // 作業ツリーの設定で CRLF になっていても読む（.gitattributes で LF にしてある）
        let line = line.strip_suffix('\r').unwrap_or(line);
        if i == 0 || line.is_empty() {
            continue;
        }
        let cols: Vec<&str> = line.split('\t').collect();
        if cols.len() != 2 {
            errors.push(format!("{} 行目: 2 列ではない", i + 1));
            continue;
        }
        rows.push((unescape(cols[0]), unescape(cols[1])));
    }
    (rows, errors)
}

/// 表の欄のエスケープを解く（\n・\t・\r・\\。\s は空白 1 つ。欄の頭と尻の空白は、エディターが消すため \s で書く）
fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut it = s.chars();
    while let Some(c) = it.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match it.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            // 頭と終わりの空白（エディタが行末の空白を消しても変わらないように、表では \s と書く）
            Some('s') => out.push(' '),
            // 文脈の区切り（apps/jade-gpui/src/i18n.rs の trc!。「リンク\c情報パネルの見出し」）
            Some('c') => out.push(CONTEXT_SEP),
            Some('\\') => out.push('\\'),
            Some(o) => {
                out.push('\\');
                out.push(o);
            }
            None => out.push('\\'),
        }
    }
    out
}

/// 英語の文に値を埋める。`{名前}` は値、`{名前|1 のとき|ほか}` は値が 1 なら前・ほかなら後ろ（数で形の変わる語）。
/// `{{`・`}}` は字の `{`・`}`。渡されていない名前は、そのまま残す
pub fn fill(template: &str, args: &[(&str, &dyn Display)]) -> String {
    let mut out = String::with_capacity(template.len() + 16);
    let mut rest = template;
    while let Some(i) = rest.find(['{', '}']) {
        out.push_str(&rest[..i]);
        let tail = &rest[i..];
        if tail.starts_with("{{") || tail.starts_with("}}") {
            out.push_str(&tail[..1]);
            rest = &tail[2..];
            continue;
        }
        let Some(close) = tail.find('}').filter(|_| tail.starts_with('{')) else {
            out.push_str(&tail[..1]);
            rest = &tail[1..];
            continue;
        };
        let body = &tail[1..close];
        let mut parts = body.split('|');
        let name = parts.next().unwrap_or("");
        match args.iter().find(|(n, _)| *n == name) {
            Some((_, value)) => match (parts.next(), parts.next()) {
                (Some(one), Some(other)) => {
                    // 値を一度 out の後ろに書いて「1」かを見てから、書いた所を語に替える（一時の文字列を作らない。描くたびに組む文のため）
                    let at = out.len();
                    let _ = write!(out, "{value}");
                    let word = if &out[at..] == "1" { one } else { other };
                    out.truncate(at);
                    out.push_str(word);
                }
                _ => {
                    let _ = write!(out, "{value}");
                }
            },
            None => out.push_str(&tail[..=close]),
        }
        rest = &tail[close + 1..];
    }
    out.push_str(rest);
    out
}

/// 訳すが、ここでは引かない文の印（定数の表の中の文。描くときに `tr` で引く。gettext の N_）
pub const fn n_(ja: &'static str) -> &'static str {
    ja
}

static TABLE: Table = Table::new(include!(concat!(env!("OUT_DIR"), "/i18n_en.rs")));

/// jade-core の文を、今の言語で
pub fn tr(ja: &'static str) -> &'static str {
    TABLE.tr(ja)
}

/// 値を埋める文（format! と同じ書き方。値は「名前 = 値」で渡す）。日本語のときは format! そのもの。
/// jade-core のエラーの文（save.rs・history.rs など）に使う
macro_rules! tf {
    ($ja:literal $(, $name:ident = $val:expr)* $(,)?) => {
        if $crate::i18n::is_ja() {
            format!($ja $(, $name = $val)*)
        } else {
            $crate::i18n::core_format_en($ja, &[$((stringify!($name), &$val as &dyn std::fmt::Display)),*])
        }
    };
}
pub(crate) use tf;

#[doc(hidden)]
pub fn core_format_en(ja: &'static str, args: &[(&str, &dyn Display)]) -> String {
    TABLE.format_en(ja, args)
}

#[cfg(test)]
mod tests {
    use super::*;

    static T: Table = Table::new(&[
        (
            "a.tsv",
            "日本語\t英語\nメモ\tNote\n{n} 件\t{n} {n|item|items}\n",
        ),
        ("b.tsv", "日本語\t英語\n改行\\nあり\tLine\\nbreak\n"),
    ]);

    #[test]
    fn 日本語は表を引かずにそのまま返す() {
        let s: &'static str = "表に無い文";
        assert!(std::ptr::eq(T.tr_in(Lang::Ja, s), s));
        assert_eq!(T.tr_in(Lang::Ja, "メモ"), "メモ");
    }

    #[test]
    fn 英語は表を引き_無ければ日本語のまま() {
        assert_eq!(T.tr_in(Lang::En, "メモ"), "Note");
        assert_eq!(T.tr_in(Lang::En, "改行\nあり"), "Line\nbreak");
        assert_eq!(T.tr_in(Lang::En, "表に無い文"), "表に無い文");
    }

    #[test]
    fn 値を埋め_数で形を変える() {
        assert_eq!(T.format_en("{n} 件", &[("n", &1)]), "1 item");
        assert_eq!(T.format_en("{n} 件", &[("n", &3)]), "3 items");
        assert_eq!(
            fill("{b} then {a}", &[("a", &"A"), ("b", &"B")]),
            "B then A"
        );
        assert_eq!(fill("{{lit}} {x}", &[("x", &2)]), "{lit} 2");
        assert_eq!(fill("{missing}", &[]), "{missing}");
    }

    // 描くたびに組む文（一覧の行の吹き出しなど）を英語にしても、割り当てを足さない: 日本語の format! と同じく、出来上がりの 1 つだけ。
    //   数で形を変える所（{n|one|other}）で、値を一度別の文字列に書いて「1」かを見ていたので、その数だけ割り当てが増えていた
    #[test]
    fn 値を埋める英語の割り当ては出来上がりの_1_つだけ() {
        let args: [(&str, &dyn Display); 2] = [("n", &3), ("what", &"Status")];
        let before = alloc_count::here();
        let s = fill("{what} ({n} {n|note|notes}, {n} {n|use|uses})", &args);
        let used = alloc_count::here() - before;
        assert_eq!(s, "Status (3 notes, 3 uses)");
        assert_eq!(used, 1, "割り当てが {used} 回");
    }

    /// このスレッドの割り当ての回数（テストの間だけ、割り当てを System に渡しながら数える。ほかのテストのスレッドは数えない）
    mod alloc_count {
        use std::alloc::{GlobalAlloc, Layout, System};
        use std::cell::Cell;

        thread_local! {
            static COUNT: Cell<usize> = const { Cell::new(0) };
        }

        pub fn here() -> usize {
            COUNT.with(Cell::get)
        }

        struct Counting;

        // SAFETY: System にそのまま渡し、このスレッドの回数を足すだけ（const の thread_local は、引いても割り当てない）
        unsafe impl GlobalAlloc for Counting {
            unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
                COUNT.with(|c| c.set(c.get() + 1));
                unsafe { System.alloc(layout) }
            }

            unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
                unsafe { System.dealloc(ptr, layout) }
            }

            unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
                COUNT.with(|c| c.set(c.get() + 1));
                unsafe { System.realloc(ptr, layout, new_size) }
            }
        }

        #[global_allocator]
        static ALLOC: Counting = Counting;
    }

    #[test]
    fn 表の文脈の区切りは_c() {
        let (rows, _) = parse_tsv("日本語\t英語\nリンク\\c情報パネルの見出し\tLinks\n");
        assert_eq!(rows[0].0, "リンク\u{1}情報パネルの見出し");
    }

    #[test]
    fn 表の形の崩れを返す() {
        let (rows, errors) = parse_tsv("見出し\n一つだけ\nよい\tgood\n");
        assert_eq!(rows, vec![("よい".to_owned(), "good".to_owned())]);
        assert_eq!(errors.len(), 1);
    }

    #[test]
    fn jade_core_の表は全部読める() {
        for (path, text) in TABLE.sources() {
            let (_, errors) = parse_tsv(text);
            assert!(errors.is_empty(), "{path}: {errors:?}");
        }
    }
}
