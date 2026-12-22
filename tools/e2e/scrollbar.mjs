// スクロールバーのつまみをつかんで少しずつ動かし、つまみがマウスに付いてくるか・逆戻りしないかを見る部品
//   （cases/scrollbar-drag.test.mjs・cases/scrollbar-drag-panels.test.mjs。R216）
import assert from 'node:assert/strict';
import { X } from './lib.mjs';

// 動かす刻み（px）と、つまみがマウスからずれてよい量（px）
export const STEP = 3;
export const SLACK = 3;

const transparent = (c) => !c || c.endsWith('00');

// 欄 box の右の端の、乗せている間だけ描く縦のバー（scrollbar.rs の Scrollbars。幅 10px の帯）。つまみは太さ 6px の四角で、
//   溝は、バーの付いた要素（id が -sb で終わる）の上下 4px の内側。欄に乗せてから読む。本文は紙の縁の内側にあるので、少し広く探す
export async function barIn(app, box) {
  const strip = { x: box.x + box.w - 24, y: box.y, w: 24, h: box.h };
  const isThumb = (q) => !transparent(q.background) && Math.abs(q.bounds[2] - 6) <= 0.5 && q.bounds[3] >= 10;
  await app.hover(box.x + box.w - 30, box.y + box.h / 2);
  const first = (await app.painted(strip)).quads.find(isThumb);
  assert.ok(first, `バーのつまみが無い（スクロールしない欄か、バーを描いていない。欄 ${JSON.stringify(box)}）`);
  // つまみは、要素の右の端から 8.6px 内側に始まる（帯 10px − 真ん中 4.4px ＋ 太さの半分 3px）
  const [tx, ty] = first.bounds;
  const owner = (await app.elements())
    .filter((e) => e.id.endsWith('-sb'))
    .map((e) => e.bounds)
    .find(([x, y, w, h]) => Math.abs(x + w - 8.6 - tx) <= 1 && ty >= y && ty <= y + h);
  const [top, bottom] = owner ? [owner[1], owner[1] + owner[3]] : [box.y, box.y + box.h];
  return {
    axis: 'y',
    track: [top + 4, bottom - 4],
    async thumb() {
      const p = await app.painted(strip);
      const q = p.quads.find(isThumb);
      return q ? { x: q.bounds[0], y: q.bounds[1], w: q.bounds[2], h: q.bounds[3] } : null;
    },
  };
}

// 名前の付いた横のバー（溝の要素 bar と、つまみの要素 thumb。本文の横のバー・表の下のバー）
//   開いた直後は、本文の置き場が 1〜2 コマで決まり、バーの左の端が動く（測った例で 304.8 → 328）。乗せて、描き直してから読む
export async function hbarNamed(app, bar, thumb) {
  const b0 = await app.target(bar);
  await app.hover(b0.x + b0.w / 2, b0.y + b0.h / 2);
  await app.send('frame');
  await app.send('frame');
  const b = await app.target(bar);
  return {
    axis: 'x',
    track: [b.x, b.x + b.w],
    async thumb() {
      return (await app.bounds(thumb))?.visible ? app.target(thumb) : null;
    },
  };
}

// 本文の行の並びのように、2 つの数の組で比べる位置（[行, 行の中]）が、a は b より前か
export const before = (a, b) => a[0] < b[0] || (a[0] === b[0] && a[1] < b[1] - 0.5);

// つまみをつかんで、溝の端の先まで STEP ずつ動かす（dir: 1 は下・右、-1 は上・左）。動かすたびに、つまみがマウスに付いてくるか・
//   つまみが逆戻りしないか・（content を渡せば）中身の位置が逆戻りしないかを見る。見つけた跳びと、ずれの最大を返す
export async function dragAlong(app, bar, dir, content = null) {
  const v = bar.axis === 'y';
  const at = (t) => (v ? t.y : t.x);
  const len = (t) => (v ? t.h : t.w);
  const t0 = await bar.thumb();
  assert.ok(t0, 'つまみを描いていない');
  const [lo, hi] = [bar.track[0], bar.track[1] - len(t0)];
  const fixed = v ? t0.x + t0.w / 2 : t0.y + t0.h / 2;
  const start = at(t0) + len(t0) / 2;
  const point = (d) => (v ? [fixed, start + dir * d] : [start + dir * d, fixed]);
  await app.hover(...point(0));
  await app.mouse('down', ...point(0));
  const jumps = [];
  // 一歩ごとの、つまみの位置（溝の頭からの量を、動ける長さで割った 0〜1）と中身の位置
  const samples = [];
  let worst = 0;
  let prevPos = content && (await content());
  let prev = at(t0);
  const reach = dir > 0 ? hi - at(t0) : at(t0) - lo;
  for (let d = STEP; d <= reach + 3 * STEP; d += STEP) {
    await app.mouse('move', ...point(d));
    const t = await bar.thumb();
    const want = Math.min(hi, Math.max(lo, at(t0) + dir * d));
    if (!t) {
      jumps.push(`${d}px: つまみを描いていない`);
      continue;
    }
    const off = at(t) - want;
    worst = Math.max(worst, Math.abs(off));
    if (Math.abs(off) > X(SLACK, -1)) jumps.push(`${d}px: つまみがマウスから ${off.toFixed(1)}px ずれた（つまみ ${at(t).toFixed(1)}・期待 ${want.toFixed(1)}）`);
    if (dir * (at(t) - prev) < -0.5) jumps.push(`${d}px: つまみが逆へ ${(at(t) - prev).toFixed(1)}px 戻った`);
    prev = at(t);
    const sample = { frac: (at(t) - lo) / Math.max(1, hi - lo) };
    if (content) {
      const p = await content();
      if (dir > 0 ? before(p, prevPos) : before(prevPos, p)) jumps.push(`${d}px: 中身が逆へ戻った（${prevPos} → ${p}）`);
      prevPos = p;
      sample.pos = p;
    }
    samples.push(sample);
  }
  return { jumps, worst, moved: prev - at(t0), samples };
}

// dragAlong の一歩ごとの記録から、つまみが溝の端に着く前に、中身が止まった歩を拾う（溝の端の手前の「動かない所」）。
//   つまみが進んだのに中身の位置（数の並び。どれか 1 つでも 0.05 より動けば、動いた）が前の歩と同じなら、止まった歩。
//   止まった歩の、つまみの位置（0〜1）を返す
export function stalls(samples) {
  const out = [];
  const same = (p, q) => p.length === q.length && p.every((v, k) => Math.abs(v - q[k]) <= 0.05);
  for (let i = 1; i < samples.length; i++) {
    const [a, b] = [samples[i - 1], samples[i]];
    const moved = Math.abs(b.frac - a.frac) > 1e-3;
    const inside = b.frac > 1e-3 && b.frac < 1 - 1e-3;
    if (moved && inside && same(a.pos, b.pos)) out.push(b.frac);
  }
  return out;
}

// つまみをつかんで、つまみの頭が溝の動ける長さの frac（0〜1）の所に来るまで STEP ずつ動かし、そこで離す。
//   離す直前と、離して描き直した後の、つまみと（content を渡せば）中身の位置を返す
export async function dragTo(app, bar, frac, content = null) {
  const v = bar.axis === 'y';
  const at = (t) => (v ? t.y : t.x);
  const len = (t) => (v ? t.h : t.w);
  const t0 = await bar.thumb();
  assert.ok(t0, 'つまみを描いていない');
  const [lo, hi] = [bar.track[0], bar.track[1] - len(t0)];
  const dist = lo + frac * (hi - lo) - at(t0);
  const fixed = v ? t0.x + t0.w / 2 : t0.y + t0.h / 2;
  const start = at(t0) + len(t0) / 2;
  const point = (d) => (v ? [fixed, start + d] : [start + d, fixed]);
  await app.hover(...point(0));
  await app.mouse('down', ...point(0));
  const dir = Math.sign(dist) || 1;
  for (let d = STEP; d < Math.abs(dist); d += STEP) await app.mouse('move', ...point(dir * d));
  await app.mouse('move', ...point(dist));
  const held = await bar.thumb();
  const heldPos = content && (await content());
  await app.mouse('up', ...point(dist));
  await app.send('frame');
  await app.send('frame');
  const released = await bar.thumb();
  const releasedPos = content && (await content());
  return { held, released, heldPos, releasedPos, lo, hi };
}

// 端の先まで動かして離し、続けて逆の端の先まで動かす（はじめは溝の頭・左の端にある）。atBottom を渡せば、下の端で離す前に呼んで、
//   その答えを返す。跳んだら落とす。ずれの最大と、動いた量（溝の長さとつまみの長さの差に近いはず）も返す
export async function dragDownUp(app, bar, { content = null, atBottom = null } = {}) {
  const center = (t) => [t.x + t.w / 2, t.y + t.h / 2];
  const down = await dragAlong(app, bar, 1, content);
  const bottom = atBottom && (await atBottom());
  const held = await bar.thumb();
  await app.mouse('up', ...center(held));
  await app.send('frame');
  const released = await bar.thumb();
  const up = await dragAlong(app, bar, -1, content);
  const t = await bar.thumb();
  await app.mouse('up', ...center(t));
  assert.deepEqual([...down.jumps.map((j) => `下へ ${j}`), ...up.jumps.map((j) => `上へ ${j}`)], [], '動かしている間に跳んだ');
  return { held, released, bottom, worst: Math.max(down.worst, up.worst), moved: [down.moved, up.moved] };
}
