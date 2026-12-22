//! jade-gpui の画面の文の言語（docs/i18n.md）。仕組みは jade-core の i18n（言語の状態と表を引く所）にあり、
//! ここは jade-gpui の英語の表（apps/jade-gpui/i18n/en/**/*.tsv。build.rs が埋め込む）と、言語の決め方を持つ。
//!
//! 文の書き方:
//! - ふつうの文: `tr("設定")`
//! - 定数の表の中の文（pref_items.rs・palette.rs の項目）: 書く所は `n_("外観")`、描く所で `tr(item.label)`
//! - 値を埋める文: `tf!("「{name}」を削除しますか？", name = name)`。英語の表で語順を替えられ、
//!   数で形の変わる語は `{n|note|notes}` と書く
//! - 同じ日本語で英語が分かれる文（一覧の見出しの「リンク」は Links・操作の「リンク」は Link）:
//!   `trc!("リンク", "情報パネルの見出し")`。表の鍵は `リンク\c情報パネルの見出し`（文脈が目で分かる）。
//!   日本語のときは表を引かずに元の文を返す。鍵が表に無ければ tools/i18n-check.mjs が止める
//!
//! 言語の決め方: 設定の `language`（system・ja・en。無ければ system）。system なら Windows の表示言語が日本語のとき日本語、
//! ほかは英語。E2E と確かめでは、環境変数 `JADE_OS_LANG`（ja・en など）を Windows の表示言語の代わりに使う

pub use jade_core::i18n::{Lang, n_};
use jade_core::i18n::{Table, set_lang};

static TABLE: Table = Table::new(include!(concat!(env!("OUT_DIR"), "/i18n_en.rs")));

/// 今の言語の文
#[inline]
pub fn tr(ja: &'static str) -> &'static str {
    TABLE.tr(ja)
}

/// 言語を決めて引く（単体テストで、全体の言語を替えずに英語を見る。言語を替える前に出した文を見分けるのにも使う: drafts.rs の is_orphan_text）
pub fn tr_in(lang: Lang, ja: &'static str) -> &'static str {
    TABLE.tr_in(lang, ja)
}

/// `trc!` の英語。鍵は「日本語 + CONTEXT_SEP + 文脈」の固定の文（concat! で作るので、引くときに文字列を作らない）。
/// 表に無ければ、文脈を外した日本語（lint が止めるので、ふつうは起きない）
#[doc(hidden)]
pub fn tr_ctx_en(key: &'static str) -> &'static str {
    TABLE.get(key).unwrap_or_else(|| {
        key.split(jade_core::i18n::CONTEXT_SEP)
            .next()
            .unwrap_or(key)
    })
}

/// 文脈で英語を分ける文。`trc!("リンク", "情報パネルの見出し")`。文脈の文は画面に出ない
macro_rules! trc {
    ($ja:literal, $ctx:literal) => {
        if jade_core::i18n::is_ja() {
            $ja
        } else {
            $crate::i18n::tr_ctx_en(concat!($ja, "\u{1}", $ctx))
        }
    };
}
pub(crate) use trc;

#[doc(hidden)]
pub fn format_en(ja: &'static str, args: &[(&str, &dyn std::fmt::Display)]) -> String {
    TABLE.format_en(ja, args)
}

/// 値を埋める文（format! と同じ書き方。値は「名前 = 値」で渡す）。日本語のときは format! そのもの
macro_rules! tf {
    ($ja:literal $(, $name:ident = $val:expr)* $(,)?) => {
        if jade_core::i18n::is_ja() {
            format!($ja $(, $name = $val)*)
        } else {
            $crate::i18n::format_en($ja, &[$((stringify!($name), &$val as &dyn std::fmt::Display)),*])
        }
    };
}
pub(crate) use tf;

/// 名前を並べる区切り（日本語は「、」、英語は「, 」）。記号 1 字を表の鍵にせず、言語で選ぶ（「、」は keep-ja.tsv に「記号」で載せてある）
pub fn list_sep() -> &'static str {
    if jade_core::i18n::is_ja() {
        "、"
    } else {
        ", "
    }
}

/// 文を並べる区切り（日本語は全角の空白、英語は半角の空白。英語の文は句点で終わるので、空白 1 つで足りる）
pub fn sentence_sep() -> &'static str {
    if jade_core::i18n::is_ja() {
        "\u{3000}"
    } else {
        " "
    }
}

/// 設定の `language` の値
pub const PREF_KEY: &str = "language";

/// 「システムに合わせる」で、Windows の表示言語に合わせるか。
///   英語に訳し終えるまでは false にして、「システムに合わせる」を日本語として扱っていた（訳の途中の日本語と英語の
///   混ざった画面にならないように）。tools/i18n/todo-ja.tsv が 0 件になったので true にした。
///   今の利用者は、更新した最初の起動で設定に language=ja を書くので、日本語のまま（prefs.rs の starting_prefs）。
///   また訳していない文が出たら false に戻す（下の単体テストが、件数と食い違うと落ちる。docs/i18n.md）
pub const FOLLOW_OS: bool = true;

/// 設定の値と、Windows の表示言語から、画面の言語を決める。`os` は、設定が system で、表示言語に合わせるときだけ呼ぶ
pub fn resolve(pref: Option<&str>, os: impl FnOnce() -> Lang) -> Lang {
    resolve_with(FOLLOW_OS, pref, os)
}

/// `follow_os` が false なら、system（と無い値・知らない値）は日本語
fn resolve_with(follow_os: bool, pref: Option<&str>, os: impl FnOnce() -> Lang) -> Lang {
    match pref {
        Some("ja") => Lang::Ja,
        Some("en") => Lang::En,
        _ if follow_os => os(),
        _ => Lang::Ja,
    }
}

/// Windows の表示言語の LANGID（GetUserDefaultUILanguage）から言語を決める。日本語（主言語 0x11）なら日本語、
/// ほかと取れなかったときは英語。取れなかったときを英語にするのは、日本語の Windows では必ず取れるため
/// （今の利用者は日本語のまま）
pub fn lang_of_langid(langid: Option<u16>) -> Lang {
    const LANG_JAPANESE: u16 = 0x11;
    match langid {
        Some(id) if id & 0x3ff == LANG_JAPANESE => Lang::Ja,
        _ => Lang::En,
    }
}

/// `JADE_OS_LANG`（ja・en・de など）を LANGID に見立てる。ja は日本語、ほかは日本語でない言語
fn langid_of_env(v: &str) -> Option<u16> {
    match v.trim() {
        "" => None,
        "ja" => Some(0x0411),
        _ => Some(0x0409),
    }
}

/// Windows の表示言語（`JADE_OS_LANG` があればそちら）
pub fn os_lang() -> Lang {
    if let Ok(v) = std::env::var("JADE_OS_LANG") {
        return lang_of_langid(langid_of_env(&v));
    }
    lang_of_langid(os_langid())
}

#[cfg(windows)]
fn os_langid() -> Option<u16> {
    // SAFETY: 引数の無い問い合わせで、失敗しない（取れなければ既定の言語を返す）
    let id = unsafe { windows::Win32::Globalization::GetUserDefaultUILanguage() };
    (id != 0).then_some(id)
}

#[cfg(not(windows))]
fn os_langid() -> Option<u16> {
    None
}

/// 設定から言語を決めて使い始める（起動と、設定を変えたとき）。替わったら true
pub fn apply_pref() -> bool {
    let pref = crate::prefs::str_of(PREF_KEY);
    let lang = resolve(pref.as_deref(), os_lang);
    let changed = lang != jade_core::i18n::lang();
    set_lang(lang);
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 文脈の付いた鍵は、文脈の無い鍵と別の訳を引ける（情報パネルの見出しは Links・操作は Link）
    #[test]
    fn 文脈で英語を分ける() {
        assert_eq!(
            tr_ctx_en(concat!("リンク", "\u{1}", "情報パネルの見出し")),
            "Links"
        );
        assert_eq!(tr_in(Lang::En, "リンク"), "Link");
        // 表に無い文脈は、文脈を外した日本語
        assert_eq!(tr_ctx_en(concat!("無い文", "\u{1}", "無い文脈")), "無い文");
        // trc! の区切りの字は、表の \c と同じ
        assert_eq!("\u{1}".chars().next(), Some(jade_core::i18n::CONTEXT_SEP));
    }

    #[test]
    fn 表示言語が日本語なら日本語_ほかと取れないときは英語() {
        assert_eq!(lang_of_langid(Some(0x0411)), Lang::Ja);
        assert_eq!(lang_of_langid(Some(0x0409)), Lang::En); // 英語（米国）
        assert_eq!(lang_of_langid(Some(0x0809)), Lang::En); // 英語（英国）
        assert_eq!(lang_of_langid(Some(0x0407)), Lang::En); // ドイツ語
        assert_eq!(lang_of_langid(Some(0x0804)), Lang::En); // 中国語（簡体）
        assert_eq!(lang_of_langid(None), Lang::En);
    }

    #[test]
    fn 設定で固定すれば表示言語によらない() {
        let never = || panic!("固定のときは表示言語を見ない");
        assert_eq!(resolve(Some("ja"), never), Lang::Ja);
        assert_eq!(resolve(Some("en"), never), Lang::En);
        // 訳し終えて表示言語に合わせるようにした後（FOLLOW_OS = true）の動き
        assert_eq!(resolve_with(true, Some("ja"), never), Lang::Ja);
        assert_eq!(resolve_with(true, Some("en"), never), Lang::En);
        assert_eq!(resolve_with(true, Some("system"), || Lang::Ja), Lang::Ja);
        assert_eq!(resolve_with(true, None, || Lang::Ja), Lang::Ja);
        assert_eq!(resolve_with(true, None, || Lang::En), Lang::En);
        // 知らない値は system と同じ
        assert_eq!(resolve_with(true, Some("fr"), || Lang::En), Lang::En);
        // 合わせない間は、表示言語を読まない
        assert_eq!(resolve_with(false, None, never), Lang::Ja);
    }

    /// 「システムに合わせる」を日本語に止めておくのは、まだ訳していない文があるときだけ。訳し終えたのに止めたまま・
    /// 訳し終える前に外した、のどちらも落とす（止めたことを忘れないための仕組み。docs/i18n.md）
    #[test]
    fn 表示言語に合わせるのは_まだ訳していない文が0件のときだけ() {
        let todo = include_str!("../../../tools/i18n/todo-ja.tsv");
        let rows = todo
            .lines()
            .skip(1)
            .filter(|l| !l.trim().is_empty())
            .count();
        assert_eq!(
            FOLLOW_OS,
            rows == 0,
            "まだ訳していない文が {rows} 件。0 件なら apps/jade-gpui/src/i18n.rs の FOLLOW_OS を true に、1 件以上なら false にする"
        );
    }

    /// 訳し終えた後は、「システムに合わせる」（と言語の鍵が無いとき）を Windows の表示言語に合わせる。
    /// 今の利用者は、起動のときに language=ja を書くので、ここには来ない（prefs.rs の starting_prefs。docs/i18n.md）
    #[test]
    fn 訳し終えた後は_システムに合わせるは表示言語() {
        assert_eq!(resolve(Some("system"), || Lang::En), Lang::En);
        assert_eq!(resolve(None, || Lang::En), Lang::En);
        assert_eq!(resolve(Some("fr"), || Lang::En), Lang::En);
        assert_eq!(resolve(None, || Lang::Ja), Lang::Ja);
        // 設定で日本語を選べば、英語の Windows でも日本語
        assert_eq!(resolve(Some("ja"), || Lang::En), Lang::Ja);
    }

    #[test]
    fn 環境変数の言語の見立て() {
        assert_eq!(lang_of_langid(langid_of_env("ja")), Lang::Ja);
        assert_eq!(lang_of_langid(langid_of_env("en")), Lang::En);
        assert_eq!(lang_of_langid(langid_of_env("de")), Lang::En);
    }

    #[test]
    fn 表は全部読め_鍵が重ならない() {
        for (path, text) in TABLE.sources() {
            let (_, errors) = jade_core::i18n::parse_tsv(text);
            assert!(errors.is_empty(), "{path}: {errors:?}");
        }
        // 同じ鍵が 2 つのファイルにあるなら、訳が同じ（違えば、どちらが出るか決まらない）
        let mut all: Vec<(String, String, &str)> = TABLE
            .sources()
            .iter()
            .flat_map(|(p, t)| {
                jade_core::i18n::parse_tsv(t)
                    .0
                    .into_iter()
                    .map(move |(k, v)| (k, v, *p))
            })
            .collect();
        all.sort();
        for w in all.windows(2) {
            if w[0].0 == w[1].0 {
                assert_eq!(
                    w[0].1, w[1].1,
                    "「{}」の訳が {} と {} で違う",
                    w[0].0, w[0].2, w[1].2
                );
            }
        }
    }
}
