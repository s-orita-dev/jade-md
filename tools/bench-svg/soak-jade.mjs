// 画像のタブ・拡大表示・本文で、拡大・縮小・移動・スクロール・タブの切り替えを長くくり返し、Private のメモリを時系列で取る。
// 1 回あたり何 MB 増えるか、止めると戻るか、頭打ちがあるかを見る（2026-12-01、2.4.0 で「操作するとメモリが増える」の指摘）。
// E2E の土台（tools/e2e/lib.mjs）で、窓を出さずに release 版を動かす。E2E の全部の回しには入れない。
//
//   node tools/bench-svg/soak-jade.mjs [--dir <SVG のフォルダ>] [--per 40] [--rounds 3] [--only tab,lightbox,body,photo] [--ops zoom,drag]
//   --dir を渡すと、そのフォルダの SVG（名前順に 5 つまで）を a.svg〜e.svg の名前で一時の Vault に写して使う（名前・中身は出さない）。
//   渡さなければ、作り物の図（samples の puml-9680x1820・puml-19280x940）。
//   出力: 場面・操作ごとに、始めの Private、各回（per 回の操作）の後、止めて 4 秒後の値と、1 コマの draw の平均・最大、
//   SVG を画素にした回数。終わりに「@soak 」で始まる JSON の行を出す（JADE_E2E_EXE で別のビルドを測れる）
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
const PER = Number(arg('per', 40));
const ROUNDS = Number(arg('rounds', 3));
const ONLY = arg('only', 'tab,lightbox,body,photo').split(',');
const OPS = arg('ops', '').split(',').filter(Boolean);
const DIR = arg('dir', null);
// 1 回の操作の後に置く時間（細かい絵は、倍率・位置が 0.1 秒止まってから作り直す。人の操作の合間と同じに、毎回作り直させる）
const PAUSE = Number(arg('pause', 150));

const svgs = DIR
  ? readdirSync(DIR).filter((f) => f.endsWith('.svg')).sort().slice(0, 5).map((f, i) => [`${'abcde'[i]}.svg`, readFileSync(join(DIR, f))])
  : ['puml-9680x1820.svg', 'puml-19280x940.svg'].map((f) => [f, readFileSync(join(HERE, 'samples', f))]);

const mem = (app) => processMemory(app.proc.pid).priv;
const results = [];

async function launch(files) {
  return App.launch({ files, prefs: { treeExts: 'svg png' } });
}

// 操作の一覧。op(app, i) が i 回目の操作。stage は枠の id、ids はボタンの id。縮める・戻す向きを交互にして、倍率と位置が
//   一方へ行き過ぎないようにする
function viewerOps(stage, ids) {
  const center = async (app) => {
    const b = await app.target(stage);
    return { x: b.x + b.w / 2, y: b.y + b.h / 2 };
  };
  return {
    // Ctrl+ホイール: 等倍から 3 回拡大して 3 回縮める
    zoom: { prep: (app) => app.key('1'), op: async (app, i) => { const c = await center(app); await app.send('scroll', { x: c.x, y: c.y, dx: 0, dy: i % 6 < 3 ? 100 : -100, mods: 'ctrl' }); } },
    // ＋・− のボタン
    buttons: { prep: (app) => app.key('1'), op: (app, i) => app.click(i % 6 < 3 ? ids.in : ids.out) },
    // 等倍・全体を交互に
    keys: { op: (app, i) => app.key(i % 2 ? '0' : '1') },
    // 等倍で、押したまま 600px 動かして離す（左右に交互。細かい絵の余白の外まで動かす）
    drag: {
      prep: (app) => app.key('1'),
      op: async (app, i) => {
        const c = await center(app);
        const dir = i % 2 ? 1 : -1;
        await app.mouse('down', c.x, c.y);
        for (let k = 1; k <= 5; k++) await app.mouse('move', c.x + dir * k * 120, c.y);
        await app.mouse('up', c.x + dir * 600, c.y);
      },
    },
    // 等倍で、ホイールのスクロール（上下に交互）
    scroll: { prep: (app) => app.key('1'), op: async (app, i) => { const c = await center(app); await app.send('scroll', { x: c.x, y: c.y, dx: 0, dy: i % 6 < 3 ? -120 : 120 }); } },
  };
}

// 1 つの操作を ROUNDS × PER 回して、回ごとのメモリと 1 コマの時間を取る
async function soak(app, scene, name, { prep, op }) {
  if (OPS.length && !OPS.includes(name)) return;
  if (prep) await prep(app);
  await sleep(1500);
  const s0 = await app.state();
  const since = await app.area('image-paint', 'now');
  const start = mem(app);
  const after = [];
  // 生きているアトラスのテクスチャ（[数, MB]。古い版には無い）
  const atlas = async () => { const a = (await app.state()).atlas_textures; return a ? `${a[0]}枚 ${Math.round(a[1] / 1048576)}MB` : '-'; };
  const atlasLog = [await atlas()];
  for (let r = 0; r < ROUNDS; r++) {
    for (let i = 0; i < PER; i++) {
      await op(app, r * PER + i);
      await sleep(PAUSE);
    }
    after.push(mem(app));
    atlasLog.push(await atlas());
  }
  const frames = await app.area('image-paint', 'frames', { since });
  await sleep(4000);
  const idle = mem(app);
  atlasLog.push(await atlas());
  const s1 = await app.state();
  const draw = frames.map((f) => f[1] / 1000);
  const row = {
    scene,
    name,
    start,
    after,
    idle,
    perOpKB: Math.round(((after.at(-1) - start) * 1024) / (ROUNDS * PER)),
    drawAvg: draw.length ? +(draw.reduce((s, v) => s + v, 0) / draw.length).toFixed(2) : 0,
    drawMax: draw.length ? +Math.max(...draw).toFixed(2) : 0,
    svg: s1.svg_renders - s0.svg_renders,
    atlas: atlasLog,
  };
  results.push(row);
  console.log(`${scene.padEnd(8)} ${name.padEnd(8)} 始め ${start} → ${after.join(' → ')} MB・止めて 4 秒 ${idle} MB（1 回あたり ${row.perOpKB} KB）・draw 平均 ${row.drawAvg} 最大 ${row.drawMax} ms・SVG を画素に ${row.svg} 回・アトラス ${atlasLog.join(' → ')}`);
}

const files = { '文字.md': '文字\n\n段落\n', '本文.md': `図\n\n${svgs.map(([n]) => `![図](図/${n})\n\n段落\n`).join('\n')}${'\n段落\n'.repeat(40)}` };
for (const [n, data] of svgs) files[`図/${n}`] = data;
files['図/photo.png'] = png(11, 4000, 3000);

const viewer = viewerOps('#image-tab-stage', { in: '#it-in', out: '#it-out' });

if (ONLY.includes('tab')) {
  const app = await launch(files);
  try {
    await app.openMemo('文字');
    await sleep(1000);
    console.log(`画像のタブ: 起動の直後 ${mem(app)} MB`);
    for (const [n] of svgs) {
      await app.click(`row:file:vault/図/${n}`, { clicks: 2 });
      await app.waitFor((s) => s.viewer.view?.in_tab, { message: '画像のタブが開きません' });
    }
    await sleep(2000);
    for (const [name, o] of Object.entries(viewer)) await soak(app, 'tab', name, o);
    await soak(app, 'tab', 'switch', { op: (app) => app.key('Ctrl+Tab') });
  } finally {
    await app.close();
  }
}

if (ONLY.includes('lightbox')) {
  const app = await launch(files);
  try {
    await app.openMemo('本文');
    await sleep(2000);
    const doc = await app.doc();
    const at = Buffer.byteLength(doc.slice(0, doc.indexOf(`![図](図/${svgs[0][0]})`)));
    await app.click(`#image-${at}`, { clicks: 2 });
    await app.waitFor((s) => s.viewer.view && !s.viewer.view.in_tab, { message: '拡大表示が出ません' });
    const ops = viewerOps('#lightbox-stage', { in: '#lb-in', out: '#lb-out' });
    for (const [name, o] of Object.entries(ops)) await soak(app, 'lightbox', name, o);
  } finally {
    await app.close();
  }
}

if (ONLY.includes('body')) {
  const app = await launch(files);
  try {
    await app.openMemo('本文');
    await sleep(2000);
    // 上下に 10 回ずつ流す
    await soak(app, 'body', 'scroll', { op: (app, i) => app.scroll('#pane-l', i % 20 < 10 ? 400 : -400) });
    // 本文の拡大・縮小（Ctrl+ホイールと同じ段）
    await soak(app, 'body', 'zoom', { op: (app, i) => app.zoom(i % 6 < 3 ? 1 : -1) });
  } finally {
    await app.close();
  }
}

if (ONLY.includes('photo')) {
  const app = await launch(files);
  try {
    await app.openMemo('文字');
    await app.click('row:file:vault/図/photo.png', { clicks: 2 });
    await app.waitFor((s) => s.viewer.view?.in_tab, { message: '画像のタブが開きません' });
    await sleep(2000);
    for (const [name, o] of Object.entries(viewer)) await soak(app, 'photo', name, o);
  } finally {
    await app.close();
  }
}

console.log(`@soak ${JSON.stringify(results)}`);
process.exit(0);
