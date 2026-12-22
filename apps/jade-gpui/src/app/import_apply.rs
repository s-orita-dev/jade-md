//! 取り込みの適用で、ファイルを書く部分（画面の外＝裏で動かす。Electron 版の importer.js の applyPlan）。
//! 書く前の判断（上書きの相手・未保存の変更・場所）は画面の処理の中で済ませ、ここでは 1 件ずつ順に書く。
//! 新しいメモの名前（同じ名前があれば「(2)」）は、前の件を書いた後のフォルダを見て決めるので、順に書く必要がある

use std::path::{Path, PathBuf};

use crate::i18n::tf;

/// 取り込む 1 件
pub(super) enum ImportJob {
    /// 書く前に分かった、取り込めない理由（「フォルダ/題（理由）」）
    Fail(String),
    Write {
        /// 知らせに使う「フォルダ/題」
        label: String,
        target: Target,
        raw: Option<String>,
        body: String,
        /// 本文が参照する画像（コピー元, ファイル名）。メモの隣の images にコピーする
        images: Vec<(PathBuf, String)>,
    },
}

/// 書く先
pub(super) enum Target {
    /// 手元のメモを上書きする（`file`: 仮想パス。書く直前に未保存の変更を確かめ直すのに使う）。
    /// 読み込んだときの更新日時を渡し、他のアプリで更新されていれば書かずに知らせる。
    /// Electron 版の applyPlan は上書きで更新日時を渡さず書くが、外での編集を黙って消さないよう、jade は保存と同じく確かめる
    Existing {
        file: String,
        path: PathBuf,
        base_ms: f64,
    },
    /// フォルダに新しく作る（`stem` はファイル名に使える題）
    New { dir: PathBuf, stem: String },
}

/// 書いた結果
#[derive(Debug, PartialEq, Default)]
pub(super) struct ApplyResult {
    pub added: usize,
    pub overwritten: usize,
    /// 取り込めなかったもの（並びは jobs の順。画像のコピーの失敗はそのメモの後ろ）
    pub failed: Vec<String>,
    /// 上書きできたメモ（仮想パス）。画面が、次の読み直しで必ず読む印（mark_reread）を付ける（R94）
    pub reread: Vec<String>,
}

/// `jobs` を順に書く。前の版は `history` に残す
// 画面は 1 件ずつ apply_one を呼ぶ（書く直前に未保存を確かめるため）。続けて書いた結果は、テストで今と同じかを見る
#[cfg(test)]
pub(super) fn apply_jobs(jobs: &[ImportJob], history: Option<&Path>) -> ApplyResult {
    let mut r = ApplyResult::default();
    for job in jobs {
        apply_one(job, history, &mut r);
    }
    r
}

/// 取り込めなかったメモの知らせ（Electron 版の importer.js の applyPlan の alert と同じ文。先頭の 10 件）
pub(super) fn failed_report(failed: &[String]) -> Option<String> {
    (!failed.is_empty()).then(|| {
        tf!(
            "取り込めなかったメモが{n}件あります。\n{list}",
            n = failed.len(),
            list = failed
                .iter()
                .take(10)
                .cloned()
                .collect::<Vec<_>>()
                .join("\n")
        )
    })
}

/// 1 件書き、結果を `r` に足す。書く中で止まった（panic）ときも知らせにする
pub(super) fn apply_one(job: &ImportJob, history: Option<&Path>, r: &mut ApplyResult) {
    let label = match job {
        ImportJob::Fail(_) => String::new(),
        ImportJob::Write { label, .. } => label.clone(),
    };
    let mut one = ApplyResult::default();
    let ok = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        apply_one_inner(job, history, &mut one)
    }));
    if ok.is_err() {
        one.failed
            .push(tf!("{label}（取り込む途中で止まりました）", label = label));
    }
    r.added += one.added;
    r.overwritten += one.overwritten;
    r.failed.extend(one.failed);
    r.reread.extend(one.reread);
}

fn apply_one_inner(job: &ImportJob, history: Option<&Path>, r: &mut ApplyResult) {
    {
        let (label, target, raw, body, images) = match job {
            ImportJob::Fail(msg) => {
                r.failed.push(msg.clone());
                return;
            }
            ImportJob::Write {
                label,
                target,
                raw,
                body,
                images,
            } => (label, target, raw, body, images),
        };
        let (path, base) = match target {
            Target::Existing { path, base_ms, .. } => (path.clone(), Some(*base_ms)),
            Target::New { dir, stem } => {
                if let Err(e) = std::fs::create_dir_all(dir) {
                    r.failed.push(tf!("{label}（{e}）", label = label, e = e));
                    return;
                }
                (jade_core::save::unique_memo_path(dir, stem), None)
            }
        };
        // 前の版は履歴のスレッドに頼む（保存の版と同じ順に並べる。残せなければ history_move が errors.log に残す）
        match crate::history_move::save_memo_in(
            history,
            &path,
            raw.as_deref(),
            body,
            base,
            false,
            base.is_none(),
        ) {
            Ok(_) => {
                if let Target::Existing { file, .. } = target {
                    r.overwritten += 1;
                    // 一覧が読んだ時と同じ目盛り・同じ大きさに上書きしても、次の読み直しで読ませる（R94。新しいメモは覚えが無いので要らない）
                    r.reread.push(file.clone());
                } else {
                    r.added += 1;
                }
                // 本文が参照する画像を、取り込み先の images にコピーする（同じ名前があればコピーしない）
                if let Some(dir) = path.parent() {
                    for (src, name) in images {
                        let dest = dir.join(crate::image_store::IMAGE_DIR).join(name);
                        if !dest.exists() {
                            let _ =
                                std::fs::create_dir_all(dir.join(crate::image_store::IMAGE_DIR));
                            if let Err(e) = std::fs::copy(src, &dest) {
                                r.failed.push(tf!(
                                    "{label} の画像 {name}（{e}）",
                                    label = label,
                                    name = name,
                                    e = e
                                ));
                            }
                        }
                    }
                }
            }
            Err(e) => r.failed.push(tf!("{label}（{e}）", label = label, e = e)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    /// importer.js の applyPlan: 「取り込めなかったメモがn件あります。」と先頭 10 件（「…他」は付けない）
    #[test]
    fn failed_report_follows_electron() {
        assert_eq!(failed_report(&[]), None);
        assert_eq!(
            failed_report(&["F/a（x）".to_owned()]).as_deref(),
            Some("取り込めなかったメモが1件あります。\nF/a（x）")
        );
        let many: Vec<String> = (1..=12).map(|i| format!("m{i}")).collect();
        let text = failed_report(&many).unwrap();
        assert!(text.starts_with("取り込めなかったメモが12件あります。\nm1\n"));
        assert!(text.ends_with("\nm10"));
    }

    /// 一時フォルダに: 書く前に分かった失敗・同じ題の新しいメモ 2 件（2 件目は「(2)」）・画像付き・
    /// 他のアプリで更新された上書き（書かずに知らせ、続ける）
    #[test]
    fn applies_in_order_like_before() {
        let dir = std::env::temp_dir().join(format!("jade-import-apply-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let dest = dir.join("dest");
        fs::create_dir_all(dir.join("src")).unwrap();
        let img = dir.join("src").join("p.png");
        fs::write(&img, b"png").unwrap();
        let old = dir.join("old.md");
        fs::write(&old, "old").unwrap();
        let new = |body: &str, images: Vec<(PathBuf, String)>| ImportJob::Write {
            label: format!("F/{body}"),
            target: Target::New {
                dir: dest.clone(),
                stem: "題".into(),
            },
            raw: None,
            body: body.into(),
            images,
        };
        let jobs = [
            ImportJob::Fail("F/x（未保存の変更があります）".into()),
            new("一", vec![(img.clone(), "p.png".into())]),
            new("二", Vec::new()),
            ImportJob::Write {
                label: "F/old".into(),
                target: Target::Existing {
                    file: "F/old.md".into(),
                    path: old.clone(),
                    base_ms: 0.,
                },
                raw: None,
                body: "new".into(),
                images: Vec::new(),
            },
        ];
        let r = apply_jobs(&jobs, None);
        assert_eq!(
            r,
            ApplyResult {
                added: 2,
                overwritten: 0,
                failed: vec![
                    "F/x（未保存の変更があります）".into(),
                    "F/old（ファイルが他のアプリで更新されています）".into(),
                ],
                reread: Vec::new(),
            }
        );
        assert_eq!(fs::read_to_string(dest.join("題.md")).unwrap(), "一");
        assert_eq!(fs::read_to_string(dest.join("題 (2).md")).unwrap(), "二");
        assert_eq!(fs::read(dest.join("images").join("p.png")).unwrap(), b"png");
        assert_eq!(fs::read_to_string(&old).unwrap(), "old");
        let _ = fs::remove_dir_all(&dir);
    }

    /// 更新日時の目盛りが粗いドライブで、一覧が読んだ時と同じ目盛りの中で同じ大きさに上書きしても、取り込みの後の
    /// 読み直しで新しい中身を読む（上書きしたファイルを reread で返し、画面がそれに mark_reread を付ける。R94）
    #[test]
    fn overwrite_is_reread_with_the_same_stamp() {
        use jade_core::{IgnoreMatcher, ScanCache, scan_root_cached};
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path().join("a.md");
        fs::write(&p, "本文 #old\n").unwrap();
        let ignore = IgnoreMatcher::default();
        let (_, mut cache) = scan_root_cached(tmp.path(), "V", &ignore, &ScanCache::default());
        let at = fs::metadata(&p).unwrap().modified().unwrap();
        let base_ms = jade_core::save::disk_updated_ms(&p).unwrap();
        let r = apply_jobs(
            &[ImportJob::Write {
                label: "V/a".into(),
                target: Target::Existing {
                    file: "V/a.md".into(),
                    path: p.clone(),
                    base_ms,
                },
                raw: None,
                body: "本文 #new\n".into(),
                images: Vec::new(),
            }],
            None,
        );
        assert_eq!((r.overwritten, r.failed.len()), (1, 0), "{:?}", r.failed);
        assert_eq!(fs::read_to_string(&p).unwrap(), "本文 #new\n");
        // 同じ目盛りに入った、の真似（更新日時を前と同じに戻す。大きさは前と同じ）
        fs::File::options()
            .write(true)
            .open(&p)
            .unwrap()
            .set_modified(at)
            .unwrap();
        // 画面の mark_reread と同じく、返った仮想パスの覚えを古いことにする
        for f in &r.reread {
            cache.mark_stale(f);
        }
        let (fresh, _) = scan_root_cached(tmp.path(), "V", &ignore, &cache);
        assert_eq!(
            fresh.memos[0].body, "本文 #new\n",
            "取り込みで上書きしたメモを読み直していない（一覧が古いまま残る）"
        );
    }
}
