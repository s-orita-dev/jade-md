// タブの帯の「いつも成り立つこと」を、描いた物（要素の枠・字）から確かめる道具。
//   2.4.0 で、選んだタブの閉じるボタンがタブの塗りの外に出る・同じ所に題と閉じるボタンが 2 つ描かれる、が見つかった
//   （docs/regressions.md の R121〜）。どの操作の後でも成り立つはずのことを、ここに 1 か所にまとめ、
//   振り方の表のケース（cases/tabstrip.test.mjs）と、無作為の操作（random/app.mjs の check）の両方から呼ぶ。
//
//   見ること（ペインごと。共有モード中は帯を出さないので見ない）:
//     ・描いたタブの数が、持っているタブの数と同じ。同じタブ（同じ id）を 2 回描かない
//     ・タブの四角どうしが重ならない。並びの順に左から並ぶ
//     ・閉じるボタンが自分のタブの四角の中にある。タブが帯の中に全部見えているなら、閉じるボタンも全部見えている（押せる）
//     ・題を「…」で切るのは、タブが上限の幅に達したときだけ。上限は帯のタブで同じ（96〜240px）
//     ・タブの字が、どれかのタブの四角の中に収まる。字どうしが重ならない（同じ所に題が 2 つ描かれていない）
//     ・タブの見えている所が、帯のボタン（＋・閲覧専用・分割を閉じる）に重ならない
//     ・何も運んでいないなら、タブが運ぶ途中の薄さでなく、落とす先の層も出ていない
//     ・選んでいるタブが 1 つ（操作中のペイン。状態の tabs で見る）

const box = ([x, y, w, h]) => ({ x, y, w, h });
// a が b の中にあるか（tol は、画素の格子に合わせて置くずれの分）
const within = (a, b, tol = 1) => a.x >= b.x - tol && a.y >= b.y - tol && a.x + a.w <= b.x + b.w + tol && a.y + a.h <= b.y + b.h + tol;
const overlap = (a, b) => Math.max(0, Math.min(a.x + a.w, b.x + b.w) - Math.max(a.x, b.x)) * Math.max(0, Math.min(a.y + a.h, b.y + b.h) - Math.max(a.y, b.y));
const span = (a) => `[${[a.x, a.y, a.w, a.h].map((v) => Math.round(v * 10) / 10).join(', ')}]`;
const center = (g) => [g.x + g.w / 2, g.y + g.h / 2];
const hits = (b, [x, y]) => x >= b.x && x <= b.x + b.w && y >= b.y && y <= b.y + b.h;
// 運んでいる間のタブの字の不透明度（DRAGGING_TAB_OPACITY 0.45 → 不透明の字で 0x73、選んでいないタブの半透明の字で 0x45 以下）と、
// 運んでいないときの半透明の字（Dark の補足の字 0x91）の間で分ける
const FAINT_ALPHA = 0x80;
// タブの幅の上限と下限（panes.rs の TAB_MAX_W・TAB_MIN_W。入りきらないときは、帯の幅をタブの数で分けた幅を上限にする）
const TAB_MAX_W = 240;
const TAB_MIN_W = 96;

// 帯の id の並び（左のペインは 1、右は 0。panes.rs の render_tabs の id）
const sideIx = (side) => (side === 'l' ? 1 : 0);

/**
 * タブの帯の約束の破れを、文の配列で返す（破れが無ければ空）。
 * @param app lib.mjs の App
 * @param s   app.state() の結果（無ければ取る）
 */
export async function tabStripProblems(app, s = null) {
  s ??= await app.state();
  const out = [];
  if (s.share?.sharing) return out;
  const split = Array.isArray(s.other_tabs);
  const files = (t) => t.map((x) => (typeof x === 'string' ? x : x.file));
  const cur = files(s.tabs);
  // 分割していないときの 1 つのペインは、右のペインで分割を閉じると「右」のまま（active_left が false。タブの id は tab-r-…）
  const panes = split ? (s.active_left === false ? { l: s.other_tabs, r: cur } : { l: cur, r: s.other_tabs }) : s.active_left === false ? { r: cur } : { l: cur };
  const all = await app.elements('');
  const tips = all.filter((e) => e.id.startsWith('tooltip:') && e.visible).map((e) => box(e.visible));
  // 右クリックのメニューなど、帯の上に重ねて出す箱の字は除く（帯の字ではない）
  const overlays = all.filter((e) => /^(ctx-menu|tab-menu|pane-menu)/.test(e.id) && e.visible).map((e) => box(e.visible));
  const onTop = (g) => [...tips, ...overlays].some((t) => hits(t, center(g)));

  for (const [side, want] of Object.entries(panes)) {
    const name = side === 'l' ? '左' : '右';
    const tabRe = new RegExp(`^tab-${side}-(\\d+)$`);
    const closeRe = new RegExp(`^tab-close-${side}-(\\d+)$`);
    const tabEls = all.filter((e) => tabRe.test(e.id));
    // 同じ id を 2 回描いた（同じタブが 2 つ）
    const seen = new Map();
    for (const e of tabEls) seen.set(e.id, (seen.get(e.id) ?? 0) + 1);
    for (const [id, n] of seen) if (n > 1) out.push(`${name}のペイン: タブ ${id} を ${n} 回描いた`);
    if (seen.size !== want.length) out.push(`${name}のペイン: 描いたタブが ${seen.size} 個、持っているタブが ${want.length} 個`);
    const tabs = [...new Map(tabEls.map((e) => [Number(tabRe.exec(e.id)[1]), e])).entries()].sort((a, b) => a[0] - b[0]);
    const closes = new Map(all.filter((e) => closeRe.test(e.id)).map((e) => [Number(closeRe.exec(e.id)[1]), e]));
    const ix = sideIx(side);
    const buttons = all.filter((e) => [`tab-new-${ix}`, `tab-lock-${ix}`, `tab-close-pane-${ix}`].includes(e.id) && e.visible);

    for (let k = 0; k < tabs.length; k++) {
      const [i, e] = tabs[k];
      const b = box(e.bounds);
      // 閉じるボタン
      const c = closes.get(i);
      if (!c) out.push(`${name}のペイン: タブ ${i} に閉じるボタンが無い`);
      else {
        const cb = box(c.bounds);
        if (!within(cb, b)) out.push(`${name}のペイン: タブ ${i} の閉じるボタン ${span(cb)} が、タブの四角 ${span(b)} の外にある`);
        const fully = e.visible && e.visible[2] >= e.bounds[2] - 1;
        if (fully && !(c.visible && c.visible[2] >= c.bounds[2] - 1)) out.push(`${name}のペイン: タブ ${i} は全部見えているのに、閉じるボタンが隠れている（押せない）`);
      }
      // 隣のタブ（並びの順に左から、重ならない）
      if (k + 1 < tabs.length) {
        const [j, n] = tabs[k + 1];
        const nb = box(n.bounds);
        if (nb.x < b.x + b.w - 1) out.push(`${name}のペイン: タブ ${i} ${span(b)} とタブ ${j} ${span(nb)} が重なる`);
      }
      // 帯のボタンに重ならない
      if (e.visible) {
        const v = box(e.visible);
        for (const btn of buttons) {
          // 重なりの幅が 1px（画素の格子に合わせて置くずれ。125% で 1 画素 = 0.8px）を超えるときだけ
          const bv = box(btn.visible);
          if (Math.min(v.x + v.w, bv.x + bv.w) - Math.max(v.x, bv.x) > 1 && overlap(v, bv) > 1) out.push(`${name}のペイン: タブ ${i} ${span(v)} が、帯のボタン ${btn.id} ${span(box(btn.visible))} に重なる`);
        }
      }
    }

    // 帯の字
    const strip = all.find((e) => e.id === `tab-strip-${side}` && e.visible);
    if (!strip || !tabs.length) continue;
    const p = await app.painted(box(strip.visible));
    const glyphs = p.glyphs.filter((g) => g.font && g.visible).map((g) => ({ ...box(g.visible), color: g.color, text: g.font.text, size: g.font.size }));
    const mine = glyphs.filter((g) => !onTop(g));
    for (const g of mine) {
      if (!tabs.some(([, e]) => within(g, box(e.bounds)))) out.push(`${name}のペイン: 字 ${JSON.stringify(g.text ?? '')} ${span(g)} が、どのタブの四角にも収まらない`);
    }
    // 字どうしが重なる（同じ所に題が 2 つ）。半分より多く重なるものだけ（隣の字の端が触れるのは数えない）
    for (let a = 0; a < mine.length; a++) {
      for (let b2 = a + 1; b2 < mine.length; b2++) {
        const [g, h] = [mine[a], mine[b2]];
        const o = overlap(g, h);
        if (o > 0.5 * Math.min(g.w * g.h, h.w * h.h) && o > 4) {
          out.push(`${name}のペイン: 字 ${JSON.stringify(g.text ?? '')} ${span(g)} と ${JSON.stringify(h.text ?? '')} ${span(h)} が重なって描かれている`);
          a = mine.length; // 1 つ見つければ足りる
          break;
        }
      }
    }
    // 題を「…」で切るのは、タブが上限の幅に達したときだけ。上限は帯のタブで同じ（TAB_MIN_W〜TAB_MAX_W。panes.rs の tab_cap_of）なので、
    //   題の切れたタブは、どれも同じ幅で、ほかのタブより狭くない。それより狭いのに切れているなら、タブの幅が中身より小さく
    //   計られている（R121 の、見分けが短いときの現れ。閉じるボタンは中に残り、題だけが切れる）。
    //   見分け（字が小さい）の「…」は、見分けの最大の幅（120px）で切れることがあるので、題の大きさの字だけを見る
    const cutTabs = [];
    for (const [i, e] of tabs) {
      const b = box(e.bounds);
      const own = mine.filter((g) => within(g, b));
      const size = Math.max(0, ...own.map((g) => g.size ?? 0));
      const cut = own.find((g) => g.text === '…' && (g.size ?? 0) >= size);
      const title = (want[i] ?? '').split('/').pop();
      if (cut && !title.includes('…')) cutTabs.push([i, b]);
    }
    if (cutTabs.length) {
      const cap = Math.max(...cutTabs.map(([, b]) => b.w));
      if (cap < TAB_MIN_W - 1 || cap > TAB_MAX_W + 1) out.push(`${name}のペイン: 題の切れたタブの幅 ${Math.round(cap)}px が、上限の幅の範囲（${TAB_MIN_W}〜${TAB_MAX_W}px）の外`);
      for (const [i, b] of cutTabs) {
        if (b.w < cap - 1) out.push(`${name}のペイン: タブ ${i} ${span(b)} は上限の幅（${Math.round(cap)}px）より狭いのに、題が「…」で切れている`);
      }
      for (const [i, e] of tabs) {
        if (e.bounds[2] > cap + 1) out.push(`${name}のペイン: タブ ${i} ${span(box(e.bounds))} が、題の切れたタブの上限の幅（${Math.round(cap)}px）より広い`);
      }
    }
    // 運ぶ途中の薄さが残っていない（何も運んでいないとき）
    if (!s.drag) {
      const faint = mine.filter((g) => parseInt(g.color.slice(7, 9), 16) < FAINT_ALPHA);
      if (faint.length) out.push(`${name}のペイン: 何も運んでいないのに、タブの字が薄い（${faint[0].color}）`);
    }
  }
  if (!s.drag) {
    const layers = all.filter((e) => e.id.startsWith('drop-layer') && e.visible);
    if (layers.length) out.push(`何も運んでいないのに、落とす先の層が出たまま（${layers.map((e) => e.id).join('・')}）`);
  }
  const actives = (s.tabs ?? []).filter((t) => t.active).length;
  if (s.tabs?.length && actives !== 1) out.push(`選んでいるタブが ${actives} 個`);
  return out;
}
