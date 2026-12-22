//! 更新の確認（S8）。共有フォルダにある版の情報を読み、今の版より新しいかを調べる。
//! GPUI には依存しない。知らせるところは app/update.rs、入れ替えは self_update.rs にある。

use crate::i18n::tf;
use std::path::Path;

use serde_json::Value;

/// 版の情報のファイル名。Electron 版（main/updates.js の LATEST）と同じ名前・同じ中身
/// （`{ "version": "2.0.0", "file": "Jade-Setup-2.0.0.exe", "date": ... }`）を読む。
/// この版は Electron 版 Jade を同じインストーラーで入れ替えるものとして 2.0.0 以上で配るので、Electron 版（1.x）は
/// 同じファイルから新しい版を見つけて乗り換え、この版は 1.x の版の情報を「最新」と読む（どちらも誤って知らせない）
pub const LATEST: &str = "Jade-latest.json";

/// 確認の結果
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Checked {
    UpToDate,
    /// `file` は版の情報の file（インストーラーの名前。self_update::installer で確かめる）
    Newer {
        latest: String,
        file: Option<String>,
    },
}

/// 版の比較（major.minor.patch）。a が b より新しければ true。
/// 数でない・足りない所は 0 として比べる（Electron 版の newer と同じ）
pub fn newer(a: &str, b: &str) -> bool {
    let (pa, pb) = (parts(a), parts(b));
    pa.iter()
        .zip(&pb)
        .find(|(x, y)| x != y)
        .is_some_and(|(x, y)| x > y)
}

fn parts(v: &str) -> [u64; 3] {
    let mut out = [0; 3];
    for (slot, s) in out.iter_mut().zip(v.split('.')) {
        *slot = s.trim().parse().unwrap_or(0);
    }
    out
}

/// `dir` の版の情報を読んで、`current` より新しい版があるかを調べる。読めない・形が違うときは Err
pub fn check(dir: &Path, current: &str) -> Result<Checked, String> {
    let path = dir.join(LATEST);
    let text = std::fs::read_to_string(&path).map_err(|_| {
        tf!(
            "{dir} に {LATEST} が見つかりません（共有フォルダにつながっていないか、まだリリースしていません）",
            dir = dir.display(),
            LATEST = LATEST
        )
    })?;
    latest_of(&text, current)
}

fn latest_of(text: &str, current: &str) -> Result<Checked, String> {
    // 他のツールが BOM 付きで書くことがある
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let info: Value = serde_json::from_str(text)
        .map_err(|e| tf!("{LATEST} を読めません: {e}", LATEST = LATEST, e = e))?;
    let latest = info
        .get("version")
        .and_then(Value::as_str)
        .ok_or_else(|| tf!("{LATEST} に version（文字列）がありません", LATEST = LATEST))?;
    Ok(if newer(latest, current) {
        Checked::Newer {
            latest: latest.to_owned(),
            file: info.get("file").and_then(Value::as_str).map(str::to_owned),
        }
    } else {
        Checked::UpToDate
    })
}

/// 新しい版があるときのお知らせの文
pub fn notice_text(current: &str, latest: &str) -> String {
    tf!(
        "新しい版があります（{current} → {latest}）。共有フォルダから入れ替えてください",
        current = current,
        latest = latest
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn newer_compares_numerically() {
        assert!(newer("1.2.10", "1.2.9"));
        assert!(newer("2", "1.9.9"));
        assert!(newer("0.2.0", "0.1.0"));
        assert!(!newer("1.2.3", "1.2.3"));
        assert!(!newer("1.2.2", "1.2.3"));
        assert!(!newer("1.9.9", "2"));
        // 足りない所は 0
        assert!(!newer("1.2", "1.2.0"));
        assert!(!newer("1.2.0", "1.2"));
        // 数でない所も 0
        assert!(!newer("x.y.z", "0.0.0"));
        assert!(newer("1.0.1", "1.0.x"));
    }

    /// 一時フォルダ（使い終わると消える）
    struct Dir(PathBuf);

    impl Dir {
        fn new(name: &str) -> Self {
            let d = std::env::temp_dir()
                .join(format!("jade-gpui-update-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&d);
            std::fs::create_dir_all(&d).expect("一時フォルダを作れる");
            Self(d)
        }

        fn write(&self, text: &str) {
            std::fs::write(self.0.join(LATEST), text).expect("書ける");
        }
    }

    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn check_finds_newer_version() {
        let d = Dir::new("newer");
        d.write(r#"{"version":"0.2.0","file":"Jade-Setup-0.2.0.exe","date":1}"#);
        assert_eq!(
            check(&d.0, "0.1.0"),
            Ok(Checked::Newer {
                latest: "0.2.0".into(),
                file: Some("Jade-Setup-0.2.0.exe".into())
            })
        );
    }

    #[test]
    fn check_same_or_older_is_up_to_date() {
        let d = Dir::new("same");
        d.write(r#"{"version":"0.1.0"}"#);
        assert_eq!(check(&d.0, "0.1.0"), Ok(Checked::UpToDate));
        assert_eq!(check(&d.0, "0.2.0"), Ok(Checked::UpToDate));
    }

    #[test]
    fn check_accepts_bom() {
        let d = Dir::new("bom");
        d.write("\u{feff}{\"version\":\"1.0.0\"}");
        assert_eq!(
            check(&d.0, "0.1.0"),
            Ok(Checked::Newer {
                latest: "1.0.0".into(),
                file: None
            })
        );
    }

    #[test]
    fn check_errors_when_unreadable() {
        let d = Dir::new("missing");
        let e = check(&d.0, "0.1.0").unwrap_err();
        assert!(e.contains(LATEST), "{e}");
        d.write("{壊れた");
        assert!(check(&d.0, "0.1.0").is_err());
        d.write(r#"{"file":"x.exe"}"#);
        assert!(check(&d.0, "0.1.0").is_err());
        d.write(r#"{"version":2}"#);
        assert!(check(&d.0, "0.1.0").is_err());
    }

    /// Electron 版の main/updates.js 13 行の LATEST と同じファイルを読む
    /// （同じ共有フォルダの版の情報で、Electron 版から乗り換える。build/release.js が書く名前）
    #[test]
    fn 版の情報は_electron_版と同じファイルを読む() {
        assert_eq!(LATEST, "Jade-latest.json");
    }

    #[test]
    fn notice_mentions_both_versions() {
        assert_eq!(
            notice_text("0.1.0", "0.2.0"),
            "新しい版があります（0.1.0 → 0.2.0）。共有フォルダから入れ替えてください"
        );
    }
}
