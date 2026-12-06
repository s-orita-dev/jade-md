// reentry-lint.mjs（編集欄の update の中から同じ編集欄を読む道を止める）を、実例と、すり抜けた形と、止めてはいけない形で確かめる
import test from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { findInSource, scan } from './reentry-lint.mjs';

const lines = (src) => findInSource(src).map((f) => f.line);
// 実例の版の editor/mod.rs（git にある物を読む。無い所では飛ばす）
const atRev = (rev) => {
  try {
    return execFileSync('git', ['show', `${rev}:apps/jade-gpui/src/editor/mod.rs`], { encoding: 'utf8', maxBuffer: 64 << 20 });
  } catch {
    return null;
  }
};

test('2.6.0 の実例（b983d9c3 の PreviewSource。&App を受け取る呼び返し）を見つける', (t) => {
  const src = atRev('b983d9c3');
  if (!src) return t.skip('b983d9c3 が無い');
  assert.ok(findInSource(src).some((f) => f.what.includes('&App')), '直す前の PreviewSource を見落とした');
});

test('rustfmt が折った型（f08bab34 の PreviewSource。&PreviewAsker を足した形）も見つける', (t) => {
  const src = atRev('f08bab34');
  if (!src) return t.skip('f08bab34 が無い');
  assert.ok(findInSource(src).some((f) => f.what.includes('&App')), '折った PreviewSource を見落とした');
});

test('&App を受け取る呼び返しの型を、折れた形・impl の形・mut の形でも見つける', () => {
  assert.deepEqual(lines('pub type P = Rc<dyn Fn(&WikiTarget, &App) -> Option<C>>;'), [1]);
  assert.deepEqual(lines('pub type P =\n    Rc<dyn Fn(\n        &WikiTarget,\n        &mut gpui::App,\n    ) -> Option<C>>;'), [1]);
  assert.deepEqual(lines('    on_x: Box<dyn FnMut(&mut App)>,\n'), [1]);
  assert.deepEqual(lines('    pub fn set(&mut self, f: impl Fn(&str, &App) -> bool + \'static) {\n    }'), [1]);
});

test('&App を受け取らない呼び返しと、自分の Context の後回しは通す', () => {
  assert.deepEqual(lines('pub type HeadingSource = Rc<dyn Fn(&str) -> Vec<String>>;'), []);
  assert.deepEqual(lines('        f: impl FnOnce(&mut Self, &mut Window, &mut Context<Self>) + \'static,\n'), []);
  assert.deepEqual(lines('    let n: &dyn Fn(&AppState) -> bool = &x;'), []);
});

test('自分の実体を読む書き方を、折れた形・変数に入れた形・別の呼び方でも見つける', () => {
  assert.deepEqual(lines('        let n = cx\n            .entity()\n            .read(cx)\n            .lines\n            .len();'), [1]);
  assert.deepEqual(lines('        let me = cx.entity();\n        let n = me.read(cx).lines.len();'), [2]);
  assert.deepEqual(lines('        let n = cx.read_entity(&cx.entity(), |e, _| e.lines.len());'), [1]);
  assert.deepEqual(lines('        let n = Entity::read(&cx.entity(), cx).lines.len();'), [1]);
  assert.deepEqual(lines('        let n = self.weak.upgrade().map(|e| e.read(cx).lines.len());'), [1]);
});

test('自分を読まない書き方と、理由の印のある所は通す', () => {
  assert.deepEqual(lines('        let weak = cx.entity().downgrade();'), []);
  assert.deepEqual(lines('        let me = cx.entity();\n        cx.spawn(async move |_, _| drop(me));'), []);
  assert.deepEqual(lines('        // reentry-lint: 描く所（update の外）\n        let n = cx.entity().read(cx).lines.len();'), []);
  assert.deepEqual(lines('        let t = input.read(cx).text();'), []);
});

// レビュー（polish-body。2026-12-02）が見つけた、1 つ目の見方のすり抜け
test('&App を受け取る型を、寿命付き・for<\'a>・where・境界・関数の指し・App の別名でも見つける', () => {
  // 寿命付き
  assert.deepEqual(lines("pub type P<'a> = Rc<dyn Fn(&WikiTarget, &'a App) -> Option<C>>;"), [1]);
  assert.deepEqual(lines("    f: Box<dyn Fn(&'a mut App)>,\n"), [1]);
  // dyn for<'a> Fn(…)
  assert.deepEqual(lines("pub type P = Rc<dyn for<'a> Fn(&'a WikiTarget, &'a App) -> Option<C>>;"), [1]);
  // where F: Fn(…)（関数の定義の境界）と、<F: Fn(…)>
  assert.deepEqual(lines('    pub fn set<F>(&mut self, f: F)\n    where\n        F: Fn(&WikiTarget, &App) -> bool + \'static,\n    {\n    }'), [1]);
  assert.deepEqual(lines('    pub fn set<F: FnMut(&mut App)>(&mut self, f: F) {\n    }'), [1]);
  // 関数の指し
  assert.deepEqual(lines('    source: fn(&WikiTarget, &App) -> Option<C>,\n'), [1]);
  assert.deepEqual(lines('pub type P = Option<unsafe fn(&gpui::App)>;'), [1]);
  // App の別名（type・use … as）
  assert.deepEqual(lines('type Ax = gpui::App;\npub type P = Rc<dyn Fn(&Ax) -> bool>;'), [2]);
  assert.deepEqual(lines('use gpui::{App as Ap, Context};\npub type P = Rc<dyn Fn(&mut Ap)>;'), [2]);
});

test('関数の定義・App で始まる別の型・App を受け取らない関数の指しは通す', () => {
  assert.deepEqual(lines('    fn show(&mut self, cx: &mut App) {\n    }'), []);
  assert.deepEqual(lines('    f: fn(&AppState) -> bool,\n'), []);
  assert.deepEqual(lines('    f: Box<dyn Fn(&\'a AppState)>,\n'), []);
  assert.deepEqual(lines('    f: fn(&str) -> usize,\n'), []);
});

// レビュー（polish-body）が見つけた、2 つ目の見方のすり抜け
test('自分の実体を書き換える（update の中の update）・別名の 2 段も見つける', () => {
  assert.deepEqual(lines('        cx.entity().update(cx, |e, _| e.lines.clear());'), [1]);
  assert.deepEqual(lines('        cx\n            .entity()\n            .update(cx, |e, _| e.lines.clear());'), [1]);
  assert.deepEqual(lines('        let me = cx.entity();\n        let m2 = me.clone();\n        let n = m2.read(cx).lines.len();'), [3]);
  assert.deepEqual(lines('        let me = cx.entity();\n        let m2 = me;\n        m2.update(cx, |e, _| e.lines.clear());'), [3]);
  assert.deepEqual(lines('        cx.update_entity(&cx.entity(), |e, _| e.lines.clear());'), [1]);
  assert.deepEqual(lines('        self.weak.upgrade().map(|e| e.update(cx, |e, _| e.lines.clear()));'), [1]);
});

test('別の実体の update と、自分の別名でない名前は通す', () => {
  assert.deepEqual(lines('        input.update(cx, |i, cx| i.set_text("", cx));'), []);
  assert.deepEqual(lines('        let me = cx.entity();\n        let other = self.input.clone();\n        other.update(cx, |i, _| i.clear());'), []);
});

test('今のリポジトリは通る', () => {
  assert.deepEqual(scan(), []);
});
