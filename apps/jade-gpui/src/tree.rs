//! サイドバーのフォルダのツリー（GPUI に依存しない部分）。
//!
//! Electron 版と同じく、ルート（開いた順）→ フォルダ（名前順）→ メモ（名前順か更新日時の新しい順）の順に並べ、
//! 閉じたフォルダの中は出さない。隠したフォルダ（中のメモ・下のフォルダごと）も出さない。
//! 名前は日本語の読み順で比べ、数字は数として比べる（Electron 版の Intl.Collator('ja', { numeric: true }) と同じ）。

use crate::i18n::tr;
use std::cmp::Ordering;
use std::collections::{BTreeMap, HashSet};

/// ツリーの 1 行
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TreeRow {
    /// フォルダ（ルートを含む）。`path` は仮想パス、`depth` はルートが 0
    Dir {
        path: String,
        name: String,
        depth: usize,
        open: bool,
        /// 中にあるメモの数（下のフォルダも含む）
        count: usize,
    },
    /// メモ。`idx` は Vault の中の番号
    Memo { idx: usize, depth: usize },
    /// メモ以外のファイル（設定の「ツリーに出す拡張子」のもの）。`idx` はファイルの一覧の中の番号
    File { idx: usize, depth: usize },
    /// 新しいメモ・新しいフォルダの名前、フォルダの新しい名前を打つ欄（app/folder_ops.rs）。`folder` はフォルダの欄か
    Input { depth: usize, folder: bool },
}

/// 名前の比べ方（日本語の読み順。数字の並びは数として比べる）
pub fn name_cmp(a: &str, b: &str) -> Ordering {
    jade_core::collate::compare(a, b)
}

/// メモの並び順（Electron 版の SORTS と同じ）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SortKey {
    /// 名前順
    #[default]
    Name,
    /// 更新日時の新しい順（同じなら名前順）
    Updated,
}

impl SortKey {
    pub fn label(self) -> &'static str {
        match self {
            SortKey::Name => tr("名前順"),
            SortKey::Updated => tr("更新日時（新しい順）"),
        }
    }

    /// 次の並び順（ボタンを押すたびに切り替える）
    pub fn next(self) -> Self {
        match self {
            SortKey::Name => SortKey::Updated,
            SortKey::Updated => SortKey::Name,
        }
    }

    /// ui-state.json に書く名前（Electron 版の sortKey と同じ）
    pub fn key(self) -> &'static str {
        match self {
            SortKey::Name => "name",
            SortKey::Updated => "updated",
        }
    }

    pub fn from_key(k: &str) -> Self {
        if k == "updated" {
            SortKey::Updated
        } else {
            SortKey::Name
        }
    }

    /// 2 つのメモ（タイトル, 更新日時）を比べる
    pub fn cmp(self, a: (&str, f64), b: (&str, f64)) -> Ordering {
        match self {
            SortKey::Name => name_cmp(a.0, b.0),
            SortKey::Updated => b.1.total_cmp(&a.1).then_with(|| name_cmp(a.0, b.0)),
        }
    }
}

/// フォルダ（仮想パス）が、隠したフォルダか、その中か
pub fn is_hidden(path: &str, hidden: &[String]) -> bool {
    hidden
        .iter()
        .any(|h| path == h || path.starts_with(&format!("{h}/")))
}

/// フォルダを隠す。中にある隠し済みのフォルダは、まとめて親に吸収する（Electron 版の hideFolder と同じ）
pub fn hide_folder(hidden: &[String], path: &str) -> Vec<String> {
    let mut out: Vec<String> = hidden
        .iter()
        .filter(|h| !is_hidden(h, &[path.to_owned()]))
        .cloned()
        .collect();
    out.push(path.to_owned());
    out
}

/// `from` の項目を取り出し、`to` の項目があった位置に入れる（お気に入りの並べ替え）。
/// 下の項目に落とすとその後ろ、上の項目に落とすとその前に入る。
/// `from == to` や範囲外は何もしない。
pub fn move_item<T>(v: &mut Vec<T>, from: usize, to: usize) {
    if from == to || from >= v.len() || to >= v.len() {
        return;
    }
    let item = v.remove(from);
    v.insert(to, item);
}

/// 検索している間の行: 一致したメモもファイルも無いフォルダ（ルートも）を、中ごと出さない
/// （list.js 469 行の `searching && !count`。数える countMemos は、390 行でメモとファイルの両方を数える）
pub fn only_with_hits(rows: Vec<TreeRow>) -> Vec<TreeRow> {
    let depth_of = |r: &TreeRow| match r {
        TreeRow::Dir { depth, .. }
        | TreeRow::Memo { depth, .. }
        | TreeRow::File { depth, .. }
        | TreeRow::Input { depth, .. } => *depth,
    };
    // フォルダの行ごとに、その下にメモ・ファイルがあるか（開いているフォルダを積み、閉じるときに親へ伝える）
    let mut keep = vec![true; rows.len()];
    let mut open: Vec<(usize, usize, bool)> = Vec::new();
    let close = |open: &mut Vec<(usize, usize, bool)>, keep: &mut Vec<bool>| {
        let (i, _, has) = open.pop().expect("開いているフォルダがある");
        keep[i] = has;
        if has && let Some(parent) = open.last_mut() {
            parent.2 = true;
        }
    };
    for (i, r) in rows.iter().enumerate() {
        let d = depth_of(r);
        while open.last().is_some_and(|&(_, od, _)| od >= d) {
            close(&mut open, &mut keep);
        }
        match r {
            TreeRow::Dir { .. } => open.push((i, d, false)),
            TreeRow::Memo { .. } | TreeRow::File { .. } => {
                if let Some(top) = open.last_mut() {
                    top.2 = true;
                }
            }
            TreeRow::Input { .. } => {}
        }
    }
    while !open.is_empty() {
        close(&mut open, &mut keep);
    }
    rows.into_iter()
        .zip(keep)
        .filter_map(|(r, k)| k.then_some(r))
        .collect()
}

/// 名前の欄の行を差し込む（Electron 版の list.js の inputRow）。
/// `rename` が Some なら、そのフォルダの行を欄に置き換える（中の行はそのまま）。
/// None なら、`parent` のフォルダの行のすぐ下（中の行の先頭）に、新しいメモ・フォルダの欄を足す。
/// その行が見えていなければ何もしない
pub fn insert_input(rows: &mut Vec<TreeRow>, parent: &str, rename: Option<&str>, folder: bool) {
    let target = rename.unwrap_or(parent);
    let Some(pos) = rows
        .iter()
        .position(|r| matches!(r, TreeRow::Dir { path, .. } if path == target))
    else {
        return;
    };
    let TreeRow::Dir { depth, .. } = rows[pos] else {
        return;
    };
    if rename.is_some() {
        rows[pos] = TreeRow::Input {
            depth,
            folder: true,
        };
    } else {
        rows.insert(
            pos + 1,
            TreeRow::Input {
                depth: depth + 1,
                folder,
            },
        );
    }
}

/// `path` の中で隠したフォルダ（再表示のメニューに出す。`path` 自身は含めない）
pub fn hidden_inside<'a>(hidden: &'a [String], path: &str) -> Vec<&'a String> {
    hidden
        .iter()
        .filter(|h| h.as_str() != path && h.starts_with(&format!("{path}/")))
        .collect()
}
#[derive(Default)]
struct Node {
    dirs: BTreeMap<String, Node>,
    /// (タイトル, 更新日時, メモの番号)
    memos: Vec<(String, f64, usize)>,
    /// (ファイル名, 更新日時, ファイルの番号)
    files: Vec<(String, f64, usize)>,
    count: usize,
}

/// メモの一覧（番号, フォルダ, タイトル, 更新日時）とフォルダの一覧から、見えている行を作る。
/// `roots` はルートの名前（並べる順）、`dirs` は空のフォルダも含むフォルダの仮想パス、
/// `hidden` は隠したフォルダ（中のメモ・下のフォルダごと出さない）、`sort` はメモの並び順
pub fn build_rows<'a>(
    roots: &[String],
    memos: impl IntoIterator<Item = (usize, &'a str, &'a str, f64)>,
    files: impl IntoIterator<Item = (usize, &'a str, &'a str, f64)>,
    dirs: &[String],
    collapsed: &HashSet<String>,
    hidden: &[String],
    sort: SortKey,
) -> Vec<TreeRow> {
    let mut top: BTreeMap<String, Node> =
        roots.iter().map(|r| (r.clone(), Node::default())).collect();
    /// 仮想パスの節（無ければ途中のフォルダも作る）。ルート名が知らないものなら None
    fn node_at<'n>(top: &'n mut BTreeMap<String, Node>, path: &str) -> Option<&'n mut Node> {
        let mut parts = path.split('/');
        let mut node = top.get_mut(parts.next()?)?;
        for p in parts {
            node = node.dirs.entry(p.to_owned()).or_default();
        }
        Some(node)
    }
    for d in dirs.iter().filter(|d| !is_hidden(d, hidden)) {
        node_at(&mut top, d);
    }
    for (idx, folder, title, updated) in memos {
        if is_hidden(folder, hidden) {
            continue;
        }
        // ルートの外（知らないルート名）のメモは出さない
        if let Some(node) = node_at(&mut top, folder) {
            node.memos.push((title.to_owned(), updated, idx));
        }
    }
    for (idx, folder, name, updated) in files {
        if is_hidden(folder, hidden) {
            continue;
        }
        if let Some(node) = node_at(&mut top, folder) {
            node.files.push((name.to_owned(), updated, idx));
        }
    }

    fn count(node: &mut Node) -> usize {
        let n = node.memos.len() + node.dirs.values_mut().map(count).sum::<usize>();
        node.count = n;
        n
    }
    fn emit(
        node: &Node,
        path: &str,
        depth: usize,
        collapsed: &HashSet<String>,
        sort: SortKey,
        out: &mut Vec<TreeRow>,
    ) {
        let mut dirs: Vec<(&String, &Node)> = node.dirs.iter().collect();
        dirs.sort_by(|a, b| name_cmp(a.0, b.0));
        for (name, child) in dirs {
            let child_path = format!("{path}/{name}");
            let open = !collapsed.contains(&child_path);
            out.push(TreeRow::Dir {
                path: child_path.clone(),
                name: name.clone(),
                depth,
                open,
                count: child.count,
            });
            if open {
                emit(child, &child_path, depth + 1, collapsed, sort, out);
            }
        }
        let mut memos: Vec<&(String, f64, usize)> = node.memos.iter().collect();
        memos.sort_by(|a, b| sort.cmp((&a.0, a.1), (&b.0, b.1)));
        out.extend(
            memos
                .into_iter()
                .map(|&(_, _, idx)| TreeRow::Memo { idx, depth }),
        );
        // メモ以外のファイルは、メモの後ろに同じ並び順で
        let mut files: Vec<&(String, f64, usize)> = node.files.iter().collect();
        files.sort_by(|a, b| sort.cmp((&a.0, a.1), (&b.0, b.1)));
        out.extend(
            files
                .into_iter()
                .map(|&(_, _, idx)| TreeRow::File { idx, depth }),
        );
    }

    let mut out = Vec::new();
    for root in roots {
        let Some(node) = top.get_mut(root) else {
            continue;
        };
        count(node);
        let open = !collapsed.contains(root);
        out.push(TreeRow::Dir {
            path: root.clone(),
            name: root.clone(),
            depth: 0,
            open,
            count: node.count,
        });
        if open {
            emit(node, root, 1, collapsed, sort, &mut out);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 検索の結果は一致したメモのあるフォルダだけを開いて並べる() {
        let roots = vec!["V".to_owned(), "W".to_owned()];
        let memos = [
            (0, "V/a", "議事録", 1.),
            (1, "V/b", "議事録", 2.),
            (2, "V/b/c", "メモ", 3.),
        ];
        // ほかのルート（W）と空のフォルダ（V/d）は出さない。フォルダはどれも開く（閉じた覚えを渡さない。list.js 470 行）
        let dirs = vec!["V/d".to_owned()];
        let rows = only_with_hits(build_rows(
            &roots,
            memos,
            std::iter::empty(),
            &dirs,
            &HashSet::new(),
            &[],
            SortKey::Name,
        ));
        let names: Vec<String> = rows
            .iter()
            .map(|r| match r {
                TreeRow::Dir { path, count, .. } => format!("{path}({count})"),
                TreeRow::Memo { idx, depth } => format!("{idx}@{depth}"),
                _ => "?".into(),
            })
            .collect();
        assert_eq!(
            names,
            ["V(3)", "V/a(1)", "0@2", "V/b(2)", "V/b/c(1)", "2@3", "1@2"]
        );
        // 名前の一致したファイルだけがあるフォルダも出す（Electron 版の countMemos はファイルも数える）
        let rows = only_with_hits(build_rows(
            &roots,
            memos,
            [(0, "V/e", "図.png", 1.)],
            &[],
            &HashSet::new(),
            &[],
            SortKey::Name,
        ));
        assert!(
            rows.iter()
                .any(|r| matches!(r, TreeRow::Dir { path, .. } if path == "V/e")),
            "{rows:?}"
        );
        assert!(
            rows.iter().any(|r| matches!(r, TreeRow::File { .. })),
            "{rows:?}"
        );
    }

    #[test]
    fn move_item_down_and_up() {
        let mut v = vec!['a', 'b', 'c', 'd'];
        move_item(&mut v, 0, 2);
        assert_eq!(v, ['b', 'c', 'a', 'd']);
        move_item(&mut v, 3, 1);
        assert_eq!(v, ['b', 'd', 'c', 'a']);
    }

    #[test]
    fn move_item_ends() {
        let mut v = vec![1, 2, 3];
        move_item(&mut v, 0, 2);
        assert_eq!(v, [2, 3, 1]);
        move_item(&mut v, 2, 0);
        assert_eq!(v, [1, 2, 3]);
    }

    #[test]
    fn move_item_noop() {
        let mut v = vec![1, 2, 3];
        move_item(&mut v, 1, 1);
        move_item(&mut v, 3, 0);
        move_item(&mut v, 0, 3);
        assert_eq!(v, [1, 2, 3]);
        let mut e: Vec<i32> = vec![];
        move_item(&mut e, 0, 0);
        assert!(e.is_empty());
    }

    #[test]
    fn reading_order() {
        let mut v = vec!["画面10", "画面2", "B", "a", "c1", "か", "ア"];
        v.sort_by(|a, b| name_cmp(a, b));
        assert_eq!(v, ["a", "B", "c1", "ア", "か", "画面2", "画面10"]);
    }

    #[test]
    fn sort_by_updated_and_hide() {
        let titles = ["古い", "新しい", "隠す"];
        let memos = [
            (0, "V", "古い", 1.0),
            (1, "V", "新しい", 2.0),
            (2, "V/秘密", "隠す", 3.0),
        ];
        let roots = vec!["V".to_owned()];
        let dirs = vec!["V/秘密".to_owned(), "V/秘密/下".to_owned()];
        let hidden = vec!["V/秘密".to_owned()];
        let files = [(0, "V", "図.svg", 0.0), (1, "V/秘密", "x.pdf", 0.0)];
        let rows = build_rows(
            &roots,
            memos,
            files,
            &dirs,
            &HashSet::new(),
            &hidden,
            SortKey::Updated,
        );
        // 新しい順。隠したフォルダは、中のメモ・下のフォルダごと出さず、数にも入れない。ファイルはメモの後ろ
        assert_eq!(
            summary(&rows, &titles),
            ["vV(2)", "  新しい", "  古い", "  [0]"]
        );
        assert!(is_hidden("V/秘密/下", &hidden));
        assert!(!is_hidden("V/秘密2", &hidden));
        // 親を隠すと、中で隠していたものは親にまとめる
        assert_eq!(hide_folder(&["V/a/b".to_owned()], "V/a"), ["V/a"]);
        let h = vec!["V/a".to_owned(), "V/a/b".to_owned(), "W/c".to_owned()];
        assert_eq!(hidden_inside(&h, "V"), [&h[0], &h[1]]);
        assert_eq!(SortKey::from_key("updated"), SortKey::Updated);
        assert_eq!(SortKey::Updated.next(), SortKey::Name);
    }

    fn summary(rows: &[TreeRow], titles: &[&str]) -> Vec<String> {
        rows.iter()
            .map(|r| match r {
                TreeRow::Dir {
                    name,
                    depth,
                    open,
                    count,
                    ..
                } => {
                    format!(
                        "{}{}{name}({count})",
                        "  ".repeat(*depth),
                        if *open { "v" } else { ">" }
                    )
                }
                TreeRow::Memo { idx, depth } => format!("{}{}", "  ".repeat(*depth), titles[*idx]),
                TreeRow::File { idx, depth } => format!("{}[{idx}]", "  ".repeat(*depth)),
                TreeRow::Input { depth, folder } => {
                    format!(
                        "{}<{}>",
                        "  ".repeat(*depth),
                        if *folder { "dir" } else { "md" }
                    )
                }
            })
            .collect()
    }

    #[test]
    fn 名前の欄はフォルダの下か_そのフォルダの行に出す() {
        let titles = ["a"];
        let rows = build_rows(
            &["V".to_owned()],
            [(0, "V/sub", "a", 0.0)],
            [],
            &[],
            &HashSet::new(),
            &[],
            SortKey::Name,
        );
        let mut new_memo = rows.clone();
        insert_input(&mut new_memo, "V/sub", None, false);
        assert_eq!(
            summary(&new_memo, &titles),
            ["vV(1)", "  vsub(1)", "    <md>", "    a"]
        );
        let mut rename = rows.clone();
        insert_input(&mut rename, "V", Some("V/sub"), true);
        assert_eq!(summary(&rename, &titles), ["vV(1)", "  <dir>", "    a"]);
        // 見えていないフォルダには出さない
        let mut none = rows.clone();
        insert_input(&mut none, "V/無い", None, true);
        assert_eq!(none, rows);
    }

    #[test]
    fn rows_with_folders_first_and_collapse() {
        let titles = ["z", "a", "deep", "x10", "x9"];
        let memos = [
            (0, "V", "z", 0.0),
            (1, "V", "a", 0.0),
            (2, "V/sub/inner", "deep", 0.0),
            (3, "V/b", "x10", 0.0),
            (4, "V/b", "x9", 0.0),
        ];
        let dirs = vec![
            "V/empty".to_owned(),
            "V/sub".to_owned(),
            "V/sub/inner".to_owned(),
            "V/b".to_owned(),
        ];
        let roots = vec!["V".to_owned()];
        let rows = build_rows(
            &roots,
            memos,
            [],
            &dirs,
            &HashSet::new(),
            &[],
            SortKey::Name,
        );
        assert_eq!(
            summary(&rows, &titles),
            [
                "vV(5)",
                "  vb(2)",
                "    x9",
                "    x10",
                "  vempty(0)",
                "  vsub(1)",
                "    vinner(1)",
                "      deep",
                "  a",
                "  z",
            ]
        );
        let collapsed: HashSet<String> = ["V/sub".to_owned()].into();
        let rows = build_rows(&roots, memos, [], &dirs, &collapsed, &[], SortKey::Name);
        assert!(summary(&rows, &titles).contains(&"  >sub(1)".to_owned()));
        assert!(!summary(&rows, &titles).iter().any(|s| s.contains("deep")));
        // ルートを閉じると、ルートの行だけになる
        let collapsed: HashSet<String> = ["V".to_owned()].into();
        assert_eq!(
            build_rows(&roots, memos, [], &dirs, &collapsed, &[], SortKey::Name).len(),
            1
        );
    }

    #[test]
    fn multiple_roots_keep_given_order() {
        let roots = vec!["Work".to_owned(), "Home".to_owned()];
        let memos = [
            (0, "Home", "h", 0.0),
            (1, "Work", "w", 0.0),
            (2, "Other", "o", 0.0),
        ];
        let rows = build_rows(&roots, memos, [], &[], &HashSet::new(), &[], SortKey::Name);
        assert_eq!(
            summary(&rows, &["h", "w", "o"]),
            ["vWork(1)", "  w", "vHome(1)", "  h"]
        );
    }
}
