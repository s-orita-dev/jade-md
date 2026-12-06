// 人の使い方に近い、止めない操作の間の Private の最大と、やめて 30 秒後を取る（soak-jade.mjs は 1 回ごとに止まる）。
// 2026-12-01、2.4.0 でユーザーのタスク マネージャーが 531 MB（1 回目は 968 MB）だった数を、どの道で説明できるかを見る。
//
//   node tools/bench-svg/peak-jade.mjs [--dir <SVG のフォルダ>] [--only stuck,drag,body,tabs] [--secs 45]
//   --dir の SVG は a.svg〜e.svg の名前で一時の Vault に写す（名前・中身は出さない）。作り物の図（samples の puml-*）も足して使う。
//   stuck: 画像のタブで、ドラッグを枠の外で離し（R119 の離れない道）、ボタンを押さずに動かし続ける
//   drag:  画像のタブで、押したまま動かし続ける（止めずに。時々 0.1〜0.3 秒止まる）
//   body:  SVG を埋め込んだメモで、上下のスクロールと、本文の字の大きさの拡大・縮小を止めずにくり返す
//   tabs:  画像のタブを 10 開き、1〜2 秒ごとに切り替えながら、等倍・拡大・ドラッグをする
//   photos: 写真（4000×3000 の PNG）のタブ 10 で、tabs と同じことをする
//   memos: 字だけのメモのタブを 10 開いて切り替える（タブ 1 つの編集欄の持ちを見る）
//   JADE_E2E_EXE で別のビルドを測れる
import { readFileSync, readdirSync } from 'node:fs';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { App, processMemory } from '../e2e/lib.mjs';
import { png, sleep } from '../bench-image-lib.mjs';

const HERE = dirname(fileURLToPath(import.meta.url));
const arg = (name, def) => {
  const i = process.argv.indexOf(`--${name}`);
  return i >= 0 ? process.argv[i + 1] : def;
};
const ONLY = arg('only', 'stuck,drag,body,tabs,photos,memos').split(',');
const SECS = Number(arg('secs', 45));
const DIR = arg('dir', null);

const real = DIR ? readdirSync(DIR).filter((f) => f.endsWith('.svg')).sort().slice(0, 5).map((f, i) => [`${'abcde'[i]}.svg`, readFileSync(join(DIR, f))]) : [];
const synth = ['puml-9680x1820', 'puml-19280x940', 'puml-2686x2225', 'puml-2779x2832', 'puml-1013x5825'].map((n) => [`${n}.svg`, readFileSync(join(HERE, 'samples', `${n}.svg`))]);
const svgs = [...real, ...synth];
const mem = (app) => processMemory(app.proc.pid).priv;
const rand = (a, b) => a + Math.random() * (b - a);

// extra: 'photos' なら図の代わりに写真を、'memos' なら字だけのメモを足す（一覧に収まり、行を押せるように）
async function launch(body, extra = '') {
  const files = { '文字.md': '文字\n', '本文.md': body };
  if (extra === '') for (const [n, d] of svgs) files[`図/${n}`] = d;
  if (extra === 'photos') for (let k = 0; k < 10; k++) files[`図/p${k}.png`] = png(20 + k, 4000, 3000);
  if (extra === 'memos') for (let k = 0; k < 10; k++) files[`m${k}.md`] = `メモ ${k}\n\n${'段落の文です。\n\n'.repeat(50)}`;
  const app = await App.launch({ files, prefs: { treeExts: 'svg png' } });
  await app.openMemo('文字');
  await sleep(2000);
  return app;
}

// secs 秒の間 step を回し続け、約 1 秒ごとに Private を見る。始め・最大・やめて 30 秒後を返す
async function run(app, label, base, step) {
  let top = mem(app);
  let last = performance.now();
  const end = performance.now() + SECS * 1000;
  for (let i = 0; performance.now() < end; i++) {
    await step(i);
    if (performance.now() - last > 1000) {
      top = Math.max(top, mem(app));
      last = performance.now();
    }
  }
  top = Math.max(top, mem(app));
  const stop = mem(app);
  await sleep(30_000);
  const idle = mem(app);
  const st = await app.state();
  const a = st.atlas_textures;
  // Rust の生きている割り当て [全部, 1 MiB 以上, 最大]（MiB。機能 alloc-count で作った版のときだけ。src/alloc_count.rs）
  const heap = st.rust_heap ? `・Rust ${st.rust_heap.join('/')} MB` : '';
  const atlas = (a ? `・アトラス ${a[0]} 枚 ${Math.round(a[1] / 1048576)} MB` : '') + heap;
  console.log(`${label.padEnd(10)} 起動の直後 ${base} MB・最大 ${top} MB（+${top - base}）・やめた時 ${stop} MB・やめて 30 秒 ${idle} MB（+${idle - base}）${atlas}`);
}

async function openTab(app, n) {
  await app.click(`row:file:vault/図/${n}`, { clicks: 2 });
  await app.waitFor((s) => s.viewer.view?.in_tab, { message: '画像のタブが開きません' });
}

async function stageCenter(app) {
  const b = await app.target('#image-tab-stage');
  return { b, x: b.x + b.w / 2, y: b.y + b.h / 2 };
}

if (ONLY.includes('stuck')) {
  const app = await launch('本文\n');
  try {
    const base = mem(app);
    await openTab(app, svgs[0][0]);
    await app.key('1');
    await sleep(1000);
    const c = await stageCenter(app);
    await app.mouse('down', c.x, c.y);
    for (let k = 1; k <= 5; k++) await app.mouse('move', c.x - k * 30, c.y);
    await app.mouse('up', c.x - 150, c.b.y - 12);
    await run(app, 'stuck', base, async (i) => {
      await app.hover(c.x + Math.sin(i / 7) * 400, c.y + Math.cos(i / 11) * 250);
      await sleep(i % 15 === 0 ? rand(100, 300) : 16);
    });
  } finally {
    await app.close();
  }
}

if (ONLY.includes('drag')) {
  const app = await launch('本文\n');
  try {
    const base = mem(app);
    await openTab(app, svgs[0][0]);
    await app.key('1');
    await sleep(1000);
    const c = await stageCenter(app);
    await app.mouse('down', c.x, c.y);
    await run(app, 'drag', base, async (i) => {
      await app.mouse('move', c.x + Math.sin(i / 7) * 400, c.y + Math.cos(i / 11) * 250);
      await sleep(i % 15 === 0 ? rand(100, 300) : 16);
    });
    await app.mouse('up', c.x, c.y);
  } finally {
    await app.close();
  }
}

if (ONLY.includes('body')) {
  const body = `図\n\n${svgs.map(([n]) => `![図](図/${n})\n\n段落\n`).join('\n')}${'\n段落\n'.repeat(30)}`;
  const app = await launch(body);
  try {
    const base = mem(app);
    await app.openMemo('本文');
    await sleep(2000);
    await run(app, 'body', base, async (i) => {
      if (i % 40 < 30) await app.scroll('#pane-l', i % 30 < 15 ? 500 : -500);
      else await app.zoom(i % 40 < 35 ? 1 : -1);
      await sleep(i % 10 === 0 ? rand(100, 400) : 30);
    });
  } finally {
    await app.close();
  }
}

async function tabs(label, names) {
  const app = await launch('本文\n', label === 'photos' ? 'photos' : '');
  try {
    const base = mem(app);
    for (const n of names) await openTab(app, n);
    await sleep(1000);
    const c = await stageCenter(app);
    await run(app, `${label}×${names.length}`, base, async (i) => {
      switch (i % 6) {
        case 0: await app.key('Ctrl+Tab'); break;
        case 1: await app.key('1'); break;
        case 2: await app.send('scroll', { x: c.x, y: c.y, dx: 0, dy: 100, mods: 'ctrl' }); break;
        case 3: {
          await app.mouse('down', c.x, c.y);
          for (let k = 1; k <= 4; k++) await app.mouse('move', c.x - k * 60, c.y);
          await app.mouse('up', c.x - 240, c.y);
          break;
        }
        case 4: await app.send('scroll', { x: c.x, y: c.y, dx: 0, dy: -120 }); break;
        default: await sleep(rand(300, 1200));
      }
      await sleep(rand(80, 250));
    });
  } finally {
    await app.close();
  }
}

if (ONLY.includes('tabs')) await tabs('tabs', svgs.slice(0, 10).map(([n]) => n));
if (ONLY.includes('photos')) await tabs('photos', Array.from({ length: 10 }, (_, k) => `p${k}.png`));
if (ONLY.includes('memos')) {
  const app = await launch('本文\n', 'memos');
  try {
    const base = mem(app);
    for (let k = 0; k < 10; k++) await app.openMemo(`m${k}`);
    await run(app, 'memos×10', base, async () => {
      await app.key('Ctrl+Tab');
      await sleep(rand(300, 1200));
    });
  } finally {
    await app.close();
  }
}
process.exit(0);
