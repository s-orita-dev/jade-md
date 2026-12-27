//! タブの並び（GPUI に依存しない部分）。Electron 版の「仮開き」と同じ規則にする:
//! 一覧から開いたメモは仮開き（斜体）のタブになり、次に別のメモを開くと入れ替わる。
//! タブをクリックする・編集すると、普通のタブになる。

/// タブ 1 つ
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tab<T> {
    pub id: T,
    /// 仮開き（次に開くメモと入れ替わる）
    pub preview: bool,
    /// ピン留め（左端に並べ、中クリックや「他のタブを閉じる」では閉じない）
    pub pinned: bool,
}

#[derive(Debug, Clone)]
pub struct Tabs<T> {
    items: Vec<Tab<T>>,
    active: Option<usize>,
}

impl<T> Default for Tabs<T> {
    fn default() -> Self {
        Self {
            items: Vec::new(),
            active: None,
        }
    }
}

impl<T: PartialEq + Clone> Tabs<T> {
    pub fn items(&self) -> &[Tab<T>] {
        &self.items
    }

    pub fn active(&self) -> Option<&T> {
        self.active.and_then(|i| self.items.get(i)).map(|t| &t.id)
    }

    fn position(&self, id: &T) -> Option<usize> {
        self.items.iter().position(|t| &t.id == id)
    }

    /// タブで開く。すでにあればそのタブへ移る（`preview` が false なら普通のタブにする）。
    /// 仮開きで開くときに今のタブが仮開きなら、そのタブと入れ替える
    pub fn open(&mut self, id: T, preview: bool) {
        if let Some(i) = self.position(&id) {
            if !preview {
                self.items[i].preview = false;
            }
            self.active = Some(i);
            return;
        }
        let tab = Tab {
            id,
            preview,
            pinned: false,
        };
        match self.active {
            Some(a) if preview && self.items[a].preview && !self.items[a].pinned => {
                self.items[a] = tab
            }
            Some(a) => {
                // ピン留めの並びの中には入れない
                let at = (a + 1).max(self.items.iter().take_while(|t| t.pinned).count());
                self.items.insert(at, tab);
                self.active = Some(at);
            }
            None => {
                self.items.push(tab);
                self.active = Some(self.items.len() - 1);
            }
        }
    }

    /// ピン留めを付ける・外す。付けたタブはピン留めの並びの最後へ、外したタブはピン留めの並びのすぐ後ろへ移す
    pub fn toggle_pin(&mut self, id: &T) {
        let Some(i) = self.position(id) else {
            return;
        };
        let active = self.active().cloned();
        let mut tab = self.items.remove(i);
        tab.pinned = !tab.pinned;
        tab.preview = false;
        let at = self.items.iter().take_while(|t| t.pinned).count();
        self.items.insert(at, tab);
        self.active = active.and_then(|a| self.position(&a));
    }

    /// ピン留めしていないタブのうち、`keep` 以外（「他のタブを閉じる」で閉じるもの）
    pub fn others_unpinned(&self, keep: &T) -> Vec<T> {
        self.items
            .iter()
            .filter(|t| !t.pinned && &t.id != keep)
            .map(|t| t.id.clone())
            .collect()
    }

    pub fn is_pinned(&self, id: &T) -> bool {
        self.position(id).is_some_and(|i| self.items[i].pinned)
    }

    /// 普通のタブにする（編集したとき・タブをクリックしたとき）
    pub fn pin(&mut self, id: &T) {
        if let Some(i) = self.position(id) {
            self.items[i].preview = false;
        }
    }

    /// タブを閉じる。閉じたのが今のタブなら、右隣（無ければ左隣）を今のタブにし、それを返す
    pub fn close(&mut self, id: &T) -> Option<T> {
        let i = self.position(id)?;
        self.items.remove(i);
        let was_active = self.active == Some(i);
        self.active = match self.active {
            _ if self.items.is_empty() => None,
            Some(a) if a > i => Some(a - 1),
            Some(a) if a == i => Some(i.min(self.items.len() - 1)),
            other => other,
        };
        if was_active {
            self.active().cloned()
        } else {
            None
        }
    }

    /// `delta` だけ隣のタブ（端から端へ回る）
    pub fn step(&self, delta: isize) -> Option<T> {
        let n = self.items.len() as isize;
        let a = self.active? as isize;
        let i = (a + delta).rem_euclid(n) as usize;
        Some(self.items[i].id.clone())
    }

    /// n 番目（0 から）のタブ。`usize::MAX` なら最後のタブ
    pub fn nth(&self, n: usize) -> Option<T> {
        let i = if n == usize::MAX {
            self.items.len().checked_sub(1)?
        } else {
            n
        };
        self.items.get(i).map(|t| t.id.clone())
    }

    /// タブをドラッグで並べ替える: `id` を `before` のタブの前（None なら最後）へ移す。
    /// ピン留めのタブはピン留めの並びの中に、ほかのタブはその後ろに収める
    pub fn move_before(&mut self, id: &T, before: Option<&T>) {
        let Some(i) = self.position(id) else {
            return;
        };
        if before == Some(id) {
            return;
        }
        let active = self.active().cloned();
        let tab = self.items.remove(i);
        self.place(tab, before);
        self.active = active.and_then(|a| self.position(&a));
    }

    /// もう一方のペインから移してきたタブを、`before` のタブの前（None なら最後）に入れて、今のタブにする
    pub fn insert_before(&mut self, id: T, pinned: bool, before: Option<&T>) {
        if self.position(&id).is_some() {
            return;
        }
        let tab = Tab {
            id: id.clone(),
            preview: false,
            pinned,
        };
        self.place(tab, before);
        self.active = self.position(&id);
    }

    /// 前回のタブを後から戻す: `before` のタブの前（None なら最後）に入れる。選んでいるタブは変えない
    pub fn put_back(&mut self, id: T, pinned: bool, before: Option<&T>) {
        if self.position(&id).is_some() {
            return;
        }
        let active = self.active().cloned();
        let tab = Tab {
            id,
            preview: false,
            pinned,
        };
        self.place(tab, before);
        self.active = active.and_then(|a| self.position(&a));
    }

    fn place(&mut self, tab: Tab<T>, before: Option<&T>) {
        let at = before
            .and_then(|b| self.position(b))
            .unwrap_or(self.items.len());
        let pinned = self.items.iter().take_while(|t| t.pinned).count();
        let at = if tab.pinned {
            at.min(pinned)
        } else {
            at.max(pinned)
        };
        self.items.insert(at, tab);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn order(t: &Tabs<&'static str>) -> Vec<&'static str> {
        t.items().iter().map(|t| t.id).collect()
    }

    fn three() -> Tabs<&'static str> {
        let mut t = Tabs::default();
        for id in ["a", "b", "c"] {
            t.open(id, false);
        }
        t
    }

    #[test]
    fn ドラッグで前へも後ろへも移せる() {
        let mut t = three();
        t.move_before(&"c", Some(&"a"));
        assert_eq!(order(&t), ["c", "a", "b"]);
        t.move_before(&"c", None);
        assert_eq!(order(&t), ["a", "b", "c"]);
        t.move_before(&"a", Some(&"c"));
        assert_eq!(order(&t), ["b", "a", "c"]);
        assert_eq!(t.active(), Some(&"c"));
    }

    #[test]
    fn ピン留めの並びをまたがない() {
        let mut t = three();
        t.toggle_pin(&"c");
        t.move_before(&"b", Some(&"c"));
        assert_eq!(order(&t), ["c", "b", "a"]);
        t.move_before(&"c", None);
        assert_eq!(order(&t), ["c", "b", "a"]);
    }

    #[test]
    fn 移してきたタブを入れて今のタブにする() {
        let mut t = three();
        t.insert_before("x", false, Some(&"b"));
        assert_eq!(order(&t), ["a", "x", "b", "c"]);
        assert_eq!(t.active(), Some(&"x"));
        t.insert_before("p", true, None);
        assert_eq!(order(&t), ["p", "a", "x", "b", "c"]);
        t.insert_before("a", false, None);
        assert_eq!(t.items().len(), 5);
    }

    fn ids(t: &Tabs<&'static str>) -> Vec<(&'static str, bool)> {
        t.items().iter().map(|t| (t.id, t.preview)).collect()
    }

    #[test]
    fn preview_tab_is_replaced() {
        let mut t = Tabs::default();
        t.open("a", true);
        t.open("b", true);
        assert_eq!(ids(&t), vec![("b", true)]);
        t.pin(&"b");
        t.open("c", true);
        assert_eq!(ids(&t), vec![("b", false), ("c", true)]);
        // すでにあるタブは移るだけ。普通のタブとして開けば仮開きを外す
        t.open("b", true);
        assert_eq!(t.active(), Some(&"b"));
        t.open("c", false);
        assert_eq!(ids(&t), vec![("b", false), ("c", false)]);
    }

    /// 一覧のダブルクリックの形: 1 回目で仮開き、2 回目で普通のタブになり、次に開くメモと入れ替わらない
    #[test]
    fn double_click_keeps_tab() {
        let mut t = Tabs::default();
        t.open("a", true);
        t.open("a", false);
        t.open("b", true);
        assert_eq!(ids(&t), vec![("a", false), ("b", true)]);
    }

    /// Ctrl+P で開くときの形: 普通のタブで開いても、仮開きのタブは入れ替わらずに残る
    #[test]
    fn regular_open_keeps_preview_tab() {
        let mut t = Tabs::default();
        t.open("a", true);
        t.open("b", false);
        assert_eq!(ids(&t), vec![("a", true), ("b", false)]);
    }

    #[test]
    fn new_tab_goes_right_of_active() {
        let mut t = Tabs::default();
        t.open("a", false);
        t.open("b", false);
        t.open("a", false);
        t.open("c", false);
        assert_eq!(ids(&t), vec![("a", false), ("c", false), ("b", false)]);
        assert_eq!(t.active(), Some(&"c"));
    }

    #[test]
    fn close_moves_to_neighbor() {
        let mut t = Tabs::default();
        for id in ["a", "b", "c"] {
            t.open(id, false);
        }
        t.open("b", false);
        assert_eq!(t.close(&"b"), Some("c"));
        assert_eq!(t.close(&"a"), None); // 今のタブではない
        assert_eq!(t.active(), Some(&"c"));
        assert_eq!(t.close(&"c"), None);
        assert_eq!(t.active(), None);
    }

    #[test]
    fn pinned_tabs_stay_left() {
        let mut t = Tabs::default();
        for id in ["a", "b", "c"] {
            t.open(id, false);
        }
        t.toggle_pin(&"c");
        assert_eq!(
            t.items().iter().map(|x| x.id).collect::<Vec<_>>(),
            vec!["c", "a", "b"]
        );
        assert_eq!(t.active(), Some(&"c"));
        // ピン留めのタブから開いても、ピン留めの並びの後ろに入る
        t.open("d", true);
        assert_eq!(t.items()[1].id, "d");
        // 「他のタブを閉じる」はピン留めを残す
        assert_eq!(t.others_unpinned(&"a"), vec!["d", "b"]);
        t.toggle_pin(&"c");
        assert!(!t.is_pinned(&"c"));
    }

    #[test]
    fn step_and_nth() {
        let mut t = Tabs::default();
        for id in ["a", "b", "c"] {
            t.open(id, false);
        }
        assert_eq!(t.step(1), Some("a"));
        assert_eq!(t.step(-1), Some("b"));
        assert_eq!(t.nth(0), Some("a"));
        assert_eq!(t.nth(usize::MAX), Some("c"));
        assert_eq!(t.nth(5), None);
    }
}
