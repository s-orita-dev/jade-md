//! E2E の状態と命令を、Electron 版の E2E のファイルごとに分けたもの。
//! 1 つのファイル（`editing.rs` など）は、そのファイルのケースを書き起こすセッションだけが触る。
//! この mod.rs は、35 のファイルを並べるだけで、ケースを足すときには触らない。
//! 状態は `{ ...core の項目, "editing": {...}, "sidebar": {...} }` の形（core は上の段、ほかは領域の名前の段）。

mod block_cut;
mod calloutfold;
mod core;
mod drafts;
mod editing;
mod errorlog;
mod export;
mod files;
mod firstrun;
mod foreign;
mod home;
mod image_paint;
mod linenumbers;
mod linkpreview;
mod lock;
mod motion;
mod palette;
mod perf;
mod pointer;
mod queue;
mod search;
mod selection;
mod settings;
mod shape;
mod share;
mod shortcuts;
mod sidebar;
mod status;
mod statusbar;
mod tablesort;
mod tabname;
mod tagrename;
mod textsize;
mod updates;
mod viewer;
mod watch;
mod wikiheading;

mod prelude {
    pub(super) use super::super::super::*;
    pub(super) use serde_json::{Value, json};
}

use prelude::*;

/// 領域（Rust のモジュール => 状態の段の名前・命令の頭）
macro_rules! areas {
    ($($m:ident => $name:literal,)*) => {
        /// 今の状態。領域の段の名前が core の項目と同じなら Err（上書きして core の項目を消さないため。search の領域と core の search など）
        pub(super) fn state(app: &mut JadeApp, window: &mut Window, cx: &mut Context<JadeApp>) -> Result<Value, String> {
            let mut out = core::state(app, window, cx);
            if let Value::Object(map) = &mut out {
                $(
                    if let Some(v) = $m::state(app, window, cx) {
                        if map.contains_key($name) {
                            return Err(format!(
                                "領域 {} の段の名前が、core の状態の項目と同じです（areas/{}.rs の state は None を返し、ほかの領域の段か命令で出します）",
                                $name, stringify!($m)
                            ));
                        }
                        map.insert($name.into(), v);
                    }
                )*
            }
            Ok(out)
        }

        /// `<領域>.<名前>` の命令
        pub(super) fn command(
            app: &mut JadeApp,
            area: &str,
            name: &str,
            req: &Value,
            window: &mut Window,
            cx: &mut Context<JadeApp>,
        ) -> Result<Value, String> {
            let found = match area {
                "core" => core::command(app, name, req, window, cx),
                $($name => $m::command(app, name, req, window, cx),)*
                _ => return Err(format!("知らない領域: {area}")),
            };
            found.unwrap_or_else(|| Err(format!("知らない命令: {area}.{name}")))
        }
    };
}

areas! {
    block_cut => "block-cut",
    calloutfold => "calloutfold",
    drafts => "drafts",
    editing => "editing",
    errorlog => "errorlog",
    export => "export",
    files => "files",
    firstrun => "firstrun",
    foreign => "foreign",
    home => "home",
    image_paint => "image-paint",
    linenumbers => "linenumbers",
    linkpreview => "linkpreview",
    lock => "lock",
    motion => "motion",
    palette => "palette",
    perf => "perf",
    pointer => "pointer",
    queue => "queue",
    search => "search",
    selection => "selection",
    settings => "settings",
    shape => "shape",
    share => "share",
    shortcuts => "shortcuts",
    sidebar => "sidebar",
    status => "status",
    statusbar => "statusbar",
    tablesort => "tablesort",
    tabname => "tabname",
    tagrename => "tagrename",
    textsize => "textsize",
    updates => "updates",
    viewer => "viewer",
    watch => "watch",
    wikiheading => "wikiheading",
}
