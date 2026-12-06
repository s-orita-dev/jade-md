// （jade-rs）設定「本文の領域」（pageFit）をオフにして、本文を「本文の幅」（pageWidth）までに抑えたときも、本文のどの物も、
//   オンのときと同じ形で描き、幅だけを抑える。ユーザーが実機で見つけた（2026-12-02）: オフにすると、コールアウトの題が 1 字ずつ縦に
//   並び、枠の上の線をはみ出した。行を幅の箱に包む所（editor/render.rs の on_page）が、本文の幅が無いときと違う組み方をしていた。
//   確かめ方: 同じ本文を、①オンで、行の幅が X になる窓 と ②オフで、本文の幅を X にして、窓はそれより広く の 2 通りで描き、
//   行ごとに、高さと、描いた字の位置（行の左上の端から）を比べる。幅が同じなら、どの物も同じに組めるはず。
//   Electron 版は、本文の幅を抑えても、題と本文を左に寄せて置く（style.css 426・446 行の .e-page。margin: 0）
import assert from 'node:assert/strict';
import { describe, it, before, after, App } from '../lib.mjs';
import { encodeRgbaPng } from '../../bench-image-lib.mjs';

// 本文に出る物を一通り（コールアウトの題・畳んだコールアウト・表・コードブロック・図・画像・HTML ブロック・数式・区切り線・
//   引用・リスト・見出し）
const DOC = [
  '# 見本の見出し',
  '',
  '本文の段落。ふつうの行。',
  '',
  '> [!tip] 種別の札の右に置く題の文',
  '> コールアウトの中の行。',
  '',
  '> [!note]- 畳んだコールアウトの題',
  '> 畳んで隠す行。',
  '',
  '| 項目 | 説明 |',
  '| --- | --- |',
  '| frontmatter | メモの先頭に書く設定の欄。長めの説明の文を置いて、列の幅の配り方を見る。 |',
  '| tags | タグ |',
  '',
  '```js',
  'const a = 1;',
  '```',
  '',
  '```mermaid',
  'graph LR',
  '  A[始め] --> B[終わり]',
  '```',
  '',
  '![見本の画像](images/縞.png)',
  '',
  '<div><b>HTML</b> のブロック</div>',
  '',
  '$$',
  'a^2 + b^2 = c^2',
  '$$',
  '',
  '---',
  '',
  '> 引用の行',
  '',
  '- 箇条書き 1',
  '  - 入れ子',
  '1. 番号付き',
  '- [ ] チェック',
  '',
  '## 二つ目の見出し',
  '',
  '最後の行',
  '',
].join('\n');

// 縞の画像（200×60）
function stripes() {
  const w = 200;
  const h = 60;
  const px = Buffer.alloc(w * h * 4);
  for (let i = 0; i < w * h; i++) px.set((i % w) % 20 < 10 ? [40, 120, 200, 255] : [230, 230, 230, 255], i * 4);
  return encodeRgbaPng(w, h, px);
}

// 行の箱（#ln-N）ごとに、左の端・幅・高さと、描いた字（行の左上の端からの位置。上から、左から並べる）を集める
//   窓の下の端で切れた行は、本文の幅によって切れ方が変わり、下の帯の字も拾うので入れない
async function shapes(app) {
  const bottom = (await app.state()).viewport[1] - 60;
  const all = await app.elements('ln');
  // 行番号の欄（#ln-num-N）の字は、行の形に入れない
  const nums = new Map(all.filter((e) => e.id.startsWith('ln-num-')).map((e) => [e.id.slice(7), e.bounds]));
  const rows = all.filter((e) => /^ln-\d+$/.test(e.id) && e.bounds[3] > 0 && e.bounds[1] + e.bounds[3] <= bottom);
  const out = new Map();
  for (const r of rows) {
    const [x, y, w, h] = r.bounds;
    // 名前で頼むと、裏で描き終えた図に替わって消えた行を待って止まるので、集めた枠で頼む
    const p = await app.painted({ x, y, w, h });
    const glyphs = p.glyphs
      .filter((g) => !inside(g, nums.get(r.id.slice(3))))
      .filter((g) => g.font?.text && g.bounds[0] >= x - 1 && g.bounds[0] < x + w + 1 && g.bounds[1] >= y - 2 && g.bounds[1] < y + h + 2)
      .map((g) => ({ t: g.font.text, x: g.bounds[0] - x, y: g.bounds[1] - y }))
      .sort((a, b) => a.y - b.y || a.x - b.x);
    out.set(r.id, { x, w, h, glyphs });
  }
  return out;
}

function inside(g, b) {
  return b && g.bounds[0] >= b[0] - 1 && g.bounds[0] < b[0] + b[2] + 1 && g.bounds[1] >= b[1] - 2 && g.bounds[1] < b[1] + b[3] + 2;
}

// 描き終わる（図・数式・画像を裏で描き終えて、行の高さと字の数が変わらなくなる）まで待って、形を集める。
//   裏で描く物（図・数式・HTML）は、何回か同じに見えた後に届くことがあるので、5 回（1 秒あまり）続けて同じになるまで待つ
async function settled(app) {
  let last = '';
  let same = 0;
  let s;
  for (let i = 0; i < 60 && same < 5; i++) {
    for (let k = 0; k < 3; k++) await app.send('frame');
    s = await shapes(app);
    const key = [...s].map(([id, v]) => `${id}:${Math.round(v.h)}:${v.glyphs.length}`).join(' ');
    same = key === last ? same + 1 : 0;
    last = key;
    await new Promise((r) => setTimeout(r, 250));
  }
  return s;
}

// 幅が余っているのに、細く折り返した行（3 段以上に折れていて、どの段の字も、行の幅の 3 割より狭い所に収まる）。
//   コールアウトの題が、1 段に 1〜3 字ずつ縦に並んだ形。行番号の欄の中など、オンとオフの両方で同じに崩れると、比べても差が
//   出ないので、形だけでも見る
function cramped(shapes) {
  const out = [];
  for (const [id, { w, glyphs }] of shapes) {
    const lines = [];
    for (const g of [...glyphs].sort((p, q) => p.y - q.y)) {
      const last = lines.at(-1);
      if (last && g.y - last.y < 8) last.gs.push(g);
      else lines.push({ y: g.y, gs: [g] });
    }
    if (lines.length < 3) continue;
    const span = (gs) => Math.max(...gs.map((g) => g.x)) - Math.min(...gs.map((g) => g.x));
    if (lines.every((l) => span(l.gs) < w * 0.3)) {
      const text = lines.map((l) => l.gs.sort((p, q) => p.x - q.x).map((g) => g.t).join('')).join('/');
      out.push(`${id}: ${text}`);
    }
  }
  return out;
}

// 2 つの描き方の、行ごとの違い（高さ 1px・字の位置 1px まで。倍率 1.25 の画素へのそろえ方で、0.8px ずれることがある）
function differences(on, off, { sameX = false } = {}) {
  const diffs = [];
  for (const [id, a] of on) {
    const b = off.get(id);
    if (!b) {
      diffs.push(`${id}: オフで描いていない`);
      continue;
    }
    if (sameX && Math.abs(a.x - b.x) > 1) diffs.push(`${id}: 左の端 ${Math.round(a.x)} → ${Math.round(b.x)}`);
    if (Math.abs(a.h - b.h) > 1) diffs.push(`${id}: 高さ ${Math.round(a.h)} → ${Math.round(b.h)}`);
    const fmt = (gs) => gs.map((g) => `${g.t}@${Math.round(g.x)},${Math.round(g.y)}`).join(' ').slice(0, 300);
    const same = a.glyphs.length === b.glyphs.length && a.glyphs.every((g, i) => g.t === b.glyphs[i].t && Math.abs(g.x - b.glyphs[i].x) <= 1 && Math.abs(g.y - b.glyphs[i].y) <= 1);
    if (!same) diffs.push(`${id}: 字の並びが違う\n  オン: ${fmt(a.glyphs)}\n  オフ: ${fmt(b.glyphs)}`);
  }
  for (const d of cramped(on)) diffs.push(`オンで細く折り返す ${d}`);
  for (const d of cramped(off)) diffs.push(`オフで細く折り返す ${d}`);
  return diffs;
}

// ① オン・窓 size で描いた形と、② オフ・窓を広げて行の幅を①に合わせた形
async function onAndOff(app, size) {
  await app.setPrefs({ pageFit: true });
  await app.resize(...size);
  const on = await settled(app);
  const lineW = on.get('ln-0').w;
  await app.resize(Math.min(size[0] + 500, 2400), size[1]);
  let width = size[0] - 280;
  let off;
  for (let i = 0; i < 4; i++) {
    await app.setPrefs({ pageFit: false, pageWidth: width });
    off = await settled(app);
    const d = lineW - off.get('ln-0').w;
    if (Math.abs(d) < 0.3) break;
    width += d;
  }
  await app.setPrefs({ pageFit: true });
  assert.ok(Math.abs(off.get('ln-0').w - lineW) < 0.3, `行の幅を合わせられない（オン ${lineW}・オフ ${off.get('ln-0').w}）`);
  return { on, off };
}

describe('（jade-rs）本文の幅を抑えたとき（pageFit オフ）も、本文は同じ形で組む', () => {
  let app;
  before(async () => {
    app = await App.launch({ files: { '見本.md': DOC, 'images/縞.png': stripes() }, prefs: { theme: 'dark', shape: 'frame', pageFit: true }, uiState: { showPanel: false } });
    await app.openMemo('見本');
  });
  after(async () => {
    await app?.setPrefs({ pageFit: true });
    await app?.kill();
  });

  // 広い方の窓は、オンの行の幅が、オフで合わせられる幅（本文の幅の上限 1600。pref_items.rs 236 行・Electron 版 index.html 235 行）に
  //   収まる幅にする。アプリバーと左の列を無くして本文の区画が広がり、窓 1900px ではオンの行が 1522.4px と、上限で組める 1520px を
  //   越えた（オフでは合わせられず、比べられない）
  for (const size of [[1400, 1500], [1860, 1500]]) {
    it(`（jade-rs）窓 ${size[0]}px: オンのときと、本文の幅を同じにしたオフのときで、どの行も高さと字の位置が同じ`, async () => {
      const { on, off } = await onAndOff(app, size);
      assert.deepEqual(differences(on, off), [], 'オフにすると、オンのときと違う形で組む行がある');
    });
  }

  // 窓が本文の幅より狭いときは、オンと全く同じ（左の端も同じ）
  it('（jade-rs）窓が本文の幅より狭いときは、オフでも、オンと同じ所に同じ形で組む', async () => {
    await app.resize(1100, 1500);
    await app.setPrefs({ pageFit: true });
    const on = await settled(app);
    await app.setPrefs({ pageFit: false, pageWidth: 1600 });
    const off = await settled(app);
    await app.setPrefs({ pageFit: true });
    assert.deepEqual(differences(on, off, { sameX: true }), [], '窓が狭いのに、オフでオンと違う形で組む行がある');
  });

  // 題（タイトルの欄）と本文の行は、同じ左の端から始まる（Electron 版は、どちらも左に寄せる。style.css 426・446 行）
  it('（jade-rs）本文の幅を抑えても、題と本文の行は左に寄せ、左の端がそろう', async () => {
    await app.resize(1900, 900);
    await app.setPrefs({ pageFit: true });
    const fitRow = (await settled(app)).get('ln-2').x;
    await app.setPrefs({ pageFit: false, pageWidth: 700 });
    await settled(app);
    const row = await app.target('#ln-2');
    const title = (await app.elements('title')).find((e) => e.id === 'title-field' || e.id === 'title') ?? null;
    await app.setPrefs({ pageFit: true });
    assert.ok(Math.abs(row.x - fitRow) <= 1, `本文の行が左に寄っていない（オン ${fitRow}・オフ ${row.x}）`);
    assert.ok(title, '題の欄が見つからない');
    assert.ok(Math.abs(title.bounds[0] - row.x) <= 8, `題の欄の左 ${title.bounds[0]} と本文の行の左 ${row.x} が離れている`);
  });
});

// 行番号の欄の中でも同じ。起動したときから行番号を出していると、コールアウトの題が、本文の幅を抑えなくても 1 字ずつ縦に
//   並んだ（後から設定で出したときは並ばない）。GPUI が、幅を決めずに測る問いに、前に狭い幅で折り返した大きさを返していた
//   （vendor/gpui の elements/text.rs）
describe('（jade-rs）行番号を出して起動したときも、本文は同じ形で組む', () => {
  let app;
  before(async () => {
    app = await App.launch({ files: { '見本.md': DOC, 'images/縞.png': stripes() }, prefs: { theme: 'dark', shape: 'frame', pageFit: true, lineNumbers: true }, uiState: { showPanel: false } });
    await app.openMemo('見本');
  });
  after(() => app?.kill());

  it('（jade-rs）窓 1400px・行番号あり: 細く折り返す行が無く、オフにしても同じ形で組む', async () => {
    const { on, off } = await onAndOff(app, [1400, 1500]);
    assert.deepEqual(differences(on, off), [], '行番号を出すと、崩れて組む行がある');
  });
});

// ヘルプ（アプリ自身の文。表・コールアウト・コードブロックが多い）でも同じ
describe('（jade-rs）ヘルプも、本文の幅を抑えたとき同じ形で組む', () => {
  let app;
  before(async () => {
    app = await App.launch({ files: { 'a.md': '# a\n' }, prefs: { theme: 'dark', shape: 'frame', pageFit: true }, uiState: { showPanel: false } });
    await app.key('F1');
    await app.waitFor((s) => s.doc?.title === 'ヘルプ', { message: 'ヘルプが開かない' });
  });
  after(() => app?.kill());

  it('（jade-rs）窓 1600px のヘルプ: オンのときと、本文の幅を同じにしたオフのときで、見えている行の高さと字の位置が同じ', async () => {
    const { on, off } = await onAndOff(app, [1600, 1500]);
    assert.deepEqual(differences(on, off), [], 'ヘルプで、オフにするとオンのときと違う形で組む行がある');
  });
});
