// ホームページの大きな映像を、配っている Jade（Rust 版）を本当に動かして作る。窓は出さない（tools/e2e）。
//   1. Jade に字を打ち、状態が変わるたびに画面を 1 枚ずつ写す（拡大率 2.5。寄っても字がぼけない）
//   2. 台本の時間と、カメラの寄り・引き（窓の中の四角）を決め、1 コマずつ切り出して ffmpeg に渡す
//   使い方: node site/film/film.mjs [dark|light] [出す場所] [--en]
//   出る物: 横長 hero-<明暗>.mp4 と、スマホの縦長 hero-tall-<明暗>.mp4。それぞれの .jpg は、止めて見せる 1 枚（図ができた所）
import { spawn } from 'node:child_process';
import { mkdirSync, statSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const REPO = join(dirname(fileURLToPath(import.meta.url)), '..', '..');
const { App } = await import(pathToFileURL(join(REPO, 'tools', 'e2e', 'lib.mjs')).href);
// --en: 英語のページ（/en/）の映像。英語の画面で撮り、hero-en-… に書く
const EN = process.argv.includes('--en');
const args = process.argv.slice(2).filter((a) => a !== '--en');
const look = args[0] ?? 'light';
const T = EN
  ? { title: 'Server migration', lead: 'We start **Friday at 22:00**.', head: '## On the day', task1: '- [ ] Take a backup', task2: 'Switch the connections over', a: 'A[Stop] --> B[Deploy] --> C{Works?}', yes: 'yes', d: 'Announce', no: 'no', e: 'Roll back', find: 'backup', pace: 0.62 }
  : { title: 'サーバーの移行', lead: '金曜の **22 時** に始めます。', head: '## 当日の流れ', task1: '- [ ] バックアップを取る', task2: '接続を切り替える', a: 'A[停止] --> B[配置] --> C{動く?}', yes: 'はい', d: '告知', no: 'いいえ', e: '戻す', find: 'バックアップ', pace: 1 };
const out = args[1] ?? join(REPO, 'site', 'public', 'film');
mkdirSync(out, { recursive: true });

const sizeOf = (f) => `${(statSync(f).size / 1e6).toFixed(2)} MB`;
// 1 コマを jpg にする
async function still(rgb, w, h, to) {
  const p = spawn('ffmpeg', ['-y', '-loglevel', 'error', '-f', 'rawvideo', '-pix_fmt', 'rgb24', '-s', `${w}x${h}`, '-i', '-', '-frames:v', '1', '-q:v', '3', to], { stdio: ['pipe', 'inherit', 'inherit'] });
  p.stdin.end(rgb);
  const code = await new Promise((r) => p.on('close', r));
  if (code) throw new Error(`ffmpeg（${to}）が ${code} で終わった`);
}

const FPS = 30;
const [VW, VH] = [1440, 900]; // Jade の窓（CSS の px）
// 映像の形。横長は幅の広い画面、縦長は幅の狭い画面（寄りを強くして、小さい画面でも字を読めるようにする）
const SHAPES = { wide: { file: `hero${EN ? '-en' : ''}`, w: 1920, h: 1200 }, tall: { file: `hero${EN ? '-en' : ''}-tall`, w: 960, h: 1080 } };
const SCALE = 2.5;
const ms = (t) => Math.round((t / 1000) * FPS);

const app = await App.launch({
  roots: [{ name: 'Vault', fixture: join(REPO, 'docs', 'screenshots', EN ? 'vault-en' : 'vault') }],
  uiState: { showPanel: false, showSidebar: true },
  prefs: { ...(EN ? { language: 'en' } : {}), appearance: look, windowGlass: false, hotkey: '', captureHotkey: '' },
  env: { JADE_E2E_SCALE: String(SCALE) },
});
const sleep = (t) => new Promise((r) => setTimeout(r, t));

// 映像の並び: { img（写した画面）, cam（見せる四角 [x, y, w]） }。cam は途中を滑らかにつなぐ
const shots = [];
const track = []; // 1 コマごとの [shots の番号, 目標の cam]
let cam = null;
let posterAt = 0;
async function snap() {
  await app.send('frame');
  const p = await app.pixels({ x: 0, y: 0, w: VW, h: VH });
  shots.push({ w: p.w, h: p.h, data: p.data });
}
const hold = (t) => { for (let i = 0; i < Math.max(1, ms(t)); i++) track.push([shots.length - 1, cam]); };
async function step(action, t = 70, settle = 0) {
  await action();
  if (settle) await sleep(settle);
  await snap();
  hold(t);
}
// 字を打つ。1 字ごとの間は、手で打つように少しずつ変える（乱数は使わない。何度作っても同じ映像）
let beat = 0;
const typeText = async (text, base = 62) => {
  for (const c of text) await step(() => app.type(c), base * T.pace + [0, 26, -10, 40, 8, -16][beat++ % 6]);
};

try {
  await app.resize(VW, VH);
  await app.key('Ctrl+N');
  await app.waitFor((s) => s.doc?.file === '', { message: '新しいメモが開かない' });
  await sleep(400);
  const title = await app.target('title');
  const near = (w, tall, dy = 0) => ({ wide: [title.x - w * 0.12, title.y - w * 0.12 + dy, w], tall: [title.x - 28, title.y - 70 + dy, tall] });
  await app.click('title');

  // 1. 題と書き出し（寄り）
  cam = near(640, 380);
  await snap();
  hold(700);
  await typeText(T.title);
  hold(260);
  await step(() => app.key('Enter'), 260);
  await typeText(T.lead, 58);
  await step(() => app.key('Enter'), 120);
  await step(() => app.key('Enter'), 260);
  // 2. 見出しとチェックリスト（少し下へ）
  cam = near(700, 380, 60);
  await typeText(T.head, 60);
  await step(() => app.key('Enter'), 420);
  await step(() => app.key('Enter'), 120);
  await typeText(T.task1, 54);
  await step(() => app.key('Enter'), 200);
  await typeText(T.task2, 54);
  await step(() => app.key('Enter'), 160);
  await step(() => app.key('Enter'), 260);
  // 3. 図（引きながら、書いた文が図になる）
  cam = near(860, 500, 130);
  await step(() => app.type(`\`\`\`mermaid\nflowchart LR\n  ${T.a}\n`), 420);
  await step(() => app.type(`  C -->|${T.yes}| D[${T.d}]\n`), 340);
  await step(() => app.type(`  C -->|${T.no}| E[${T.e}]\n`), 340);
  await step(() => app.type('```\n'), 300);
  await step(async () => {}, 500, 2600);
  cam = near(1000, 770, 48);
  posterAt = track.length + ms(1300);
  hold(1700);
  // 4. 全体へ引いて、保存し、名前と本文から探す
  cam = { wide: [0, 0, VW], tall: [VW / 2 - 330, 40, 660] };
  await step(() => app.key('Ctrl+S'), 1500, 900);
  await step(() => app.key('Ctrl+P'), 340, 400);
  for (const c of T.find) await step(() => app.type(c), 105, 40);
  hold(1500);
  cam = { ...cam, tall: near(1000, 770, 20).tall };
  await step(() => app.key('Escape'), 1300, 300);
} finally {
  await app.kill();
}
console.log(`写した画面 ${shots.length} 枚・映像 ${(track.length / FPS).toFixed(1)} 秒`);

for (const [shape, { file: base, w: OW, h: OH }] of Object.entries(SHAPES)) {
// ---------- カメラ: 目標へ、行き過ぎずに近づく（2 次の遅れを 2 段）。始まりは初めの目標 ----------
const cams = [];
let a = track[0][1][shape].slice();
let b = a.slice();
for (const [, goals] of track) {
  const goal = goals[shape];
  a = a.map((v, i) => v + (goal[i] - v) * 0.075);
  b = b.map((v, i) => v + (a[i] - v) * 0.075);
  const w = Math.min(VW, b[2]);
  const h = (w * OH) / OW;
  cams.push([Math.min(Math.max(0, b[0]), VW - w), Math.min(Math.max(0, b[1]), VH - h), w]);
}

// ---------- 切り出し: 面積の平均で縮める（縮まないときは線でつなぐ） ----------
function axis(from, len, outLen, limit) {
  const r = len / outLen;
  return Array.from({ length: outLen }, (_, i) => {
    const list = [];
    if (r <= 1) {
      const c = from + (i + 0.5) * r - 0.5;
      const i0 = Math.floor(c);
      const f = c - i0;
      list.push([Math.min(limit - 1, Math.max(0, i0)), 1 - f], [Math.min(limit - 1, Math.max(0, i0 + 1)), f]);
    } else {
      const s = from + i * r;
      for (let k = Math.floor(s); k < s + r; k++) {
        const cover = Math.min(k + 1, s + r) - Math.max(k, s);
        if (cover > 1e-6) list.push([Math.min(limit - 1, Math.max(0, k)), cover / r]);
      }
    }
    return list;
  });
}
const tmp = new Float32Array(OW * 3);
function render(src, [x, y, w], dst) {
  const s = src.w / VW;
  const cols = axis(x * s, w * s, OW, src.w);
  const rows = axis(y * s, ((w * OH) / OW) * s, OH, src.h);
  const row = new Map();
  const wide = (sy) => {
    let r = row.get(sy);
    if (r) return r;
    r = new Float32Array(OW * 3);
    const base = sy * src.w * 4;
    for (let i = 0; i < OW; i++) for (const [sx, k] of cols[i]) for (let c = 0; c < 3; c++) r[i * 3 + c] += src.data[base + sx * 4 + c] * k;
    row.set(sy, r);
    if (row.size > 8) row.delete(row.keys().next().value);
    return r;
  };
  for (let j = 0; j < OH; j++) {
    tmp.fill(0);
    for (const [sy, k] of rows[j]) {
      const r = wide(sy);
      for (let i = 0; i < tmp.length; i++) tmp[i] += r[i] * k;
    }
    for (let i = 0; i < tmp.length; i++) dst[j * OW * 3 + i] = tmp[i] + 0.5;
  }
}

const file = join(out, `${base}-${look}.mp4`);
const ff = spawn('ffmpeg', ['-y', '-loglevel', 'error', '-f', 'rawvideo', '-pix_fmt', 'rgb24', '-s', `${OW}x${OH}`, '-r', String(FPS), '-i', '-',
  // 色の変え方（BT.709）を決めて書き込む。決めないと BT.601 で変わり、ブラウザーでは緑に寄って見える（2026-12-22）
  '-vf', 'scale=out_color_matrix=bt709:out_range=tv', '-colorspace', 'bt709', '-color_primaries', 'bt709', '-color_trc', 'bt709', '-color_range', 'tv',
  '-an', '-c:v', 'libx264', '-preset', 'slow', '-crf', '21', '-pix_fmt', 'yuv420p', '-tune', 'animation', '-x264-params', 'chroma-qp-offset=-10', // 暗い地のわずかな暖かさ（#262522）が、圧縮で灰色に落ちるのを防ぐ
   '-movflags', '+faststart', file], { stdio: ['pipe', 'inherit', 'inherit'] });
const frame = Buffer.alloc(OW * OH * 3);
let last = '';
// 終わりの 0.6 秒は、初めの 1 コマへ溶かす（繰り返しの継ぎ目を見せない）
const FADE = ms(600);
let first = null;
const poster = join(out, `${base}-${look}.jpg`);
for (let i = 0; i < track.length; i++) {
  const key = track[i][0] + cams[i].map((v) => v.toFixed(2)).join();
  if (key !== last) render(shots[track[i][0]], cams[i], frame);
  last = key;
  first ??= Buffer.from(frame);
  const send = Buffer.from(frame);
  const t = (i - (track.length - 1 - FADE)) / FADE;
  if (t > 0) for (let k = 0; k < send.length; k++) send[k] += (first[k] - send[k]) * t;
  if (i === posterAt) await still(send, OW, OH, poster);
  if (!ff.stdin.write(send)) await new Promise((r) => ff.stdin.once('drain', r));
}
ff.stdin.end();
const code = await new Promise((r) => ff.on('close', r));
if (code) throw new Error(`ffmpeg が ${code} で終わった`);
console.log(file, sizeOf(file));
}
