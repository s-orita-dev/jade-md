//! jade-core を Node / Electron から呼ぶための N-API モジュール。
//!
//! Electron 版 Jade のメインプロセスから使う想定で、値の形は Electron 版に合わせる。
//! - メモ: `{ file, folder, title, body, meta, updated, broken }`。`meta` の `#raw` は frontmatter の元の文字
//! - 文字の位置（バックリンクの行の先頭）は、JavaScript の文字列と同じ UTF-16 の位置で返す
//! - `scanRoot` はスレッドプールで動き、Promise を返す（メインプロセスを止めない）

use std::collections::HashMap;
use std::path::PathBuf;

use jade_core::{Frontmatter, IgnoreMatcher, Memo, Query, Vault};
use napi::bindgen_prelude::*;
use napi_derive::napi;

/// frontmatter の元の文字を入れる key（Electron 版の `main/vault.js` の RAW_KEY と同じ）
const RAW_KEY: &str = "#raw";

/// メモ（Electron 版のメモと同じ形）
#[napi(object, js_name = "Memo")]
pub struct JsMemo {
    /// 仮想パス（`ルート名/サブフォルダ/タイトル.md`）
    pub file: String,
    /// 入っているフォルダの仮想パス
    pub folder: String,
    pub title: String,
    /// 本文（frontmatter を除く。LF）
    pub body: String,
    /// frontmatter の項目。`#raw` に元の文字（frontmatter が無ければ `#raw` は無い）
    pub meta: HashMap<String, String>,
    /// 更新日時（ミリ秒。fs.Stats の mtimeMs と同じ）
    pub updated: f64,
    /// UTF-8 として読めない部分があったか
    pub broken: bool,
}

impl From<Memo> for JsMemo {
    fn from(m: Memo) -> Self {
        let mut meta: HashMap<String, String> = m.meta.fields().iter().cloned().collect();
        if let Some(raw) = m.meta.raw {
            meta.insert(RAW_KEY.to_owned(), raw);
        }
        Self {
            file: m.file,
            folder: m.folder,
            title: m.title,
            body: m.body,
            meta,
            updated: m.updated_ms,
            broken: m.broken,
        }
    }
}

impl From<JsMemo> for Memo {
    fn from(m: JsMemo) -> Self {
        let mut meta = m.meta;
        let raw = meta.remove(RAW_KEY);
        // HashMap は順番を持たないので、毎回同じになるよう名前順にする（項目の並びは検索・タグに影響しない）
        let mut fields: Vec<(String, String)> = meta.into_iter().collect();
        fields.sort();
        Self {
            file: m.file,
            folder: m.folder,
            title: m.title,
            body: m.body,
            meta: Frontmatter::from_parts(raw, fields),
            updated_ms: m.updated,
            broken: m.broken,
        }
    }
}

/// 読めなかったフォルダ・ファイル
#[napi(object)]
pub struct ScanError {
    pub path: String,
    pub message: String,
}

/// `scanRoot` の結果
#[napi(object)]
pub struct ScanResult {
    /// 読んだメモ（仮想パスの順）
    pub memos: Vec<JsMemo>,
    /// フォルダの仮想パス（ルート自身は含めない。名前順）
    pub dirs: Vec<String>,
    /// 読めなかったフォルダ・ファイル（Electron 版は黙って飛ばしていたもの）
    pub errors: Vec<ScanError>,
}

pub struct ScanTask {
    dir: PathBuf,
    root_name: String,
    ignore: IgnoreMatcher,
}

impl Task for ScanTask {
    type Output = ScanResult;
    type JsValue = ScanResult;

    // スレッドプールで動く。JavaScript の値への変換（resolve）以外の重い処理はここで済ませる
    fn compute(&mut self) -> Result<Self::Output> {
        let r = jade_core::scan_root(&self.dir, &self.root_name, &self.ignore);
        Ok(ScanResult {
            memos: r.memos.into_iter().map(JsMemo::from).collect(),
            dirs: r.dirs,
            errors: r
                .errors
                .into_iter()
                .map(|e| ScanError {
                    path: e.path.display().to_string(),
                    message: e.message,
                })
                .collect(),
        })
    }

    fn resolve(&mut self, _env: Env, output: Self::Output) -> Result<Self::JsValue> {
        Ok(output)
    }
}

fn invalid_arg(message: impl Into<String>) -> Error {
    Error::new(Status::InvalidArg, message.into())
}

/// ルート（サイドバーに開いたフォルダ）をたどり、メモを読む。
/// `rootName` は仮想パスの先頭。`ignore` は設定の「除外するもの」（省略時は `node_modules`）
#[napi]
pub fn scan_root(
    dir: String,
    root_name: String,
    ignore: Option<String>,
) -> Result<AsyncTask<ScanTask>> {
    if dir.trim().is_empty() {
        return Err(invalid_arg("dir が空です"));
    }
    // ルート名は仮想パスの先頭になるので、区切りの / や、パスとして特別な名前は受け付けない
    if root_name.is_empty() || root_name.contains('/') || root_name == "." || root_name == ".." {
        return Err(invalid_arg(format!(
            "ルート名として使えません: {root_name:?}"
        )));
    }
    let ignore = ignore.map_or_else(IgnoreMatcher::default, |t| IgnoreMatcher::from_text(&t));
    Ok(AsyncTask::new(ScanTask {
        dir: PathBuf::from(dir),
        root_name,
        ignore,
    }))
}

/// 検索の条件にできなかった語
#[napi(object)]
pub struct QueryError {
    pub text: String,
    pub detail: String,
}

/// 検索の結果
#[napi(object)]
pub struct SearchResult {
    /// 一致したメモの仮想パス（仮想パスの順）
    pub files: Vec<String>,
    /// 条件にできなかった語（誤った正規表現など）
    pub errors: Vec<QueryError>,
}

/// バックリンク（リンクしているメモと、その行）
#[napi(object)]
pub struct Backlink {
    /// リンクしているメモの仮想パス
    pub file: String,
    /// リンクのある行の先頭の位置（本文の UTF-16 の位置。JavaScript の文字列の添字と同じ）
    pub line_starts: Vec<u32>,
}

/// タグの集計 1 行
#[napi(object)]
pub struct TagSummary {
    pub tag: String,
    /// そのタグが付いたメモの数
    pub memos: u32,
    /// 書いた回数の合計
    pub uses: u32,
}

/// 本文の UTF-8 の位置を、UTF-16 の位置にする
fn utf16_offset(text: &str, utf8_offset: usize) -> u32 {
    let units = text[..utf8_offset].encode_utf16().count();
    // メモは 5MB 以下しか読まないので u32 に収まる
    u32::try_from(units).unwrap_or(u32::MAX)
}

/// 読み込んだメモの集まり。検索・バックリンク・タグの集計を行う
#[napi(js_name = "Vault")]
pub struct JsVault {
    inner: Vault,
}

#[napi]
impl JsVault {
    /// メモの配列から作る（`scanRoot` の `memos` か、同じ形のもの）
    #[napi(constructor)]
    pub fn new(memos: Vec<JsMemo>) -> Self {
        Self {
            inner: Vault::new(memos.into_iter().map(Memo::from).collect()),
        }
    }

    /// メモの数
    #[napi(getter)]
    pub fn size(&self) -> u32 {
        u32::try_from(self.inner.len()).unwrap_or(u32::MAX)
    }

    /// 検索欄の書き方で探す（Electron 版のサイドバーの検索と同じ書き方）
    #[napi]
    pub fn search(&self, query: String) -> SearchResult {
        let q = Query::parse(&query);
        SearchResult {
            files: self
                .inner
                .search(&q)
                .into_iter()
                .map(|i| self.inner.memos()[i].file.clone())
                .collect(),
            errors: q
                .errors
                .into_iter()
                .map(|e| QueryError {
                    text: e.text,
                    detail: e.detail,
                })
                .collect(),
        }
    }

    /// `file` のメモへのバックリンク。メモが無ければ空
    #[napi]
    pub fn backlinks(&self, file: String) -> Vec<Backlink> {
        let Some(idx) = self.inner.find(&file) else {
            return Vec::new();
        };
        self.inner
            .backlinks(idx)
            .into_iter()
            .map(|b| {
                let src = &self.inner.memos()[b.source];
                Backlink {
                    file: src.file.clone(),
                    line_starts: b
                        .line_starts
                        .iter()
                        .map(|&p| utf16_offset(&src.body, p))
                        .collect(),
                }
            })
            .collect()
    }

    /// リンク先 `target` のメモの仮想パス（見つからなければ null）。
    /// 同じ名前のメモが複数あれば、`fromFolder` にあるものを先に使う
    #[napi]
    pub fn resolve_wiki(&self, target: String, from_folder: String) -> Option<String> {
        self.inner
            .resolve_wiki(&target, &from_folder)
            .map(|i| self.inner.memos()[i].file.clone())
    }

    /// メモのタグ（frontmatter と本文。重複なし）。メモが無ければ空
    #[napi]
    pub fn tags_of(&self, file: String) -> Vec<String> {
        self.inner
            .find(&file)
            .map(|i| self.inner.tags_of(i).map(str::to_owned).collect())
            .unwrap_or_default()
    }

    /// 全メモのタグの集計（メモの数の多い順、同数なら名前順）
    #[napi]
    pub fn tag_summary(&self) -> Vec<TagSummary> {
        self.inner
            .tag_summary()
            .into_iter()
            .map(|t| TagSummary {
                tag: t.tag,
                memos: u32::try_from(t.memos).unwrap_or(u32::MAX),
                uses: u32::try_from(t.uses).unwrap_or(u32::MAX),
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utf16_offsets() {
        let s = "あ𠮷\nx";
        assert_eq!(utf16_offset(s, 0), 0);
        assert_eq!(utf16_offset(s, "あ".len()), 1);
        assert_eq!(utf16_offset(s, "あ𠮷\n".len()), 4); // 𠮷 は UTF-16 で 2 単位
    }

    #[test]
    fn memo_round_trip_keeps_raw_and_fields() {
        let (meta, body) = jade_core::frontmatter::parse("---\nstatus: done\n---\nb");
        let memo = Memo {
            file: "R/a.md".into(),
            folder: "R".into(),
            title: "a".into(),
            body: body.into(),
            meta,
            updated_ms: 1.5,
            broken: false,
        };
        let js = JsMemo::from(memo.clone());
        assert_eq!(
            js.meta.get("#raw").map(String::as_str),
            Some("status: done")
        );
        assert_eq!(js.meta.get("status").map(String::as_str), Some("done"));
        assert_eq!(Memo::from(js), memo);
    }
}
