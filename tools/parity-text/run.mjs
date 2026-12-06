// 字の突き合わせ（Electron 版と jade-gpui の、画面の字の色・太さ・大きさ・字体と、アイコン・地・枠の線の色）を回す。
//   組（テーマ:形）ごとに、両方の版を隠したウィンドウで起動して同じ場面を作り（scenes.json）、書き出して比べ（compare.mjs）、
//   既知の違いの表（docs/parity-text.tsv）に無い違いがあれば落ちる（終了コード 1）。見つからない字・アイコン・箱が、
//   見つからない物の表（docs/parity-text-missing.tsv）と、名前か数で違っても落ちる（新しく見つからない物は、差を隠している
//   かもしれない。見つかるようになった物は、表を直す）。全部の組を回したときは、違いの表の行のうち、どの違いにも当たらなかった
//   行（直ったのに残っている行）でも落ちる。ただし、その字がいま見つからないだけの行は、直ったとはしない（知らせる）。
// 使い方: node tools/parity-text/run.mjs [--pairs light:frame,dark:block] [--jobs 3] [--out <フォルダ>] [--report] [--draft]
//   --pairs: 回す組（既定は全部の 7 組）
//   --report: 表に当たった違いと、見つからなかった字も出す
//   --draft: 表に無い違いを、表の行の形（組・場面をまとめた物）で出す（理由を書いて docs/parity-text.tsv に足す）。
//     見つからない物の表の行も、今の物で出す（docs/parity-text-missing.tsv を作り直すとき。全部の組を回し、7 組とも同じなら組を *）
//   --out: 書き出しの置き場所（既定は、回すたびに別の一時フォルダ。終わりに消す。out-dir.mjs）
//   --keep: 既定の一時フォルダを、終わりに消さずに残す（落ちた回の書き出しを見るとき）
//   --reuse: アプリを回さず、--out に前に書き出した物で比べ直す（表を直すとき）
//   --scale: 撮る拡大率（既定 1。関門は 1。1.25 は、125% の画面で字が見つからずに隠れる差を洗うとき。表・上限は 1 の物）
//   Electron 版の場所は JADE_ELECTRON_REPO（既定 C:\projects\Jade）。無ければ回さずに終わる（終了コード 0）
import { spawn } from 'node:child_process';
import { existsSync, mkdirSync, readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { applyTable, compareScenes, offsetProblems, offsetRowsUsed, parseOffsets, hiddenByMissing, MISSING_COLUMNS, missingProblems, parseMissing, stableSubject, parseTable, scaleProblems, stateCounts, stateProblems } from './compare.mjs';
import { outDir, removeOutDirOnExit } from './out-dir.mjs';
import { parseOverridesTsv } from '../theme-overrides.mjs';
import { takeRunSlot } from '../e2e/lib.mjs';

const HERE = dirname(fileURLToPath(import.meta.url));
const ROOT = resolve(HERE, '..', '..');
const TABLE = join(ROOT, 'docs', 'parity-text.tsv');
const MISSING = join(ROOT, 'docs', 'parity-text-missing.tsv');
// 区域のずれの表（compare.mjs の parseOffsets。区域ごと全部が動く不具合を見張り、表の幅に入った区域だけずらして当てる）
const OFFSETS = join(ROOT, 'docs', 'parity-text-offsets.tsv');
const offsetRows = existsSync(OFFSETS) ? parseOffsets(readFileSync(OFFSETS, 'utf8')) : [];
// 表の状態ごとの行の数の上限（{ 状態: 上限 }）。判断して減ったら、上限も下げる
const STATES = join(ROOT, 'docs', 'parity-text-states.json');
// jade-rs でわざと違えたテーマの値（tools/gen-themes.mjs が overrides.css から作る）。ここにある色の違いだけを通す
const OVERRIDES = join(ROOT, 'docs', 'theme-overrides.tsv');
// 1 組の時間切れ（ふつうは 100 秒ほど。子が固まったら止めて落とす。関門 ④ が止まったままにならないよう）
const PAIR_TIMEOUT = 600_000;
// テーマ 5 つは窓枠で、Light・Dark はブロックでも（形は窓枠とブロックの 2 つ。帳面は窓枠だけ）。
// Jade・Deep Jade は jade-rs で出さない（2026-12-01 のユーザーの決め。tools/theme-css.mjs の DROPPED_THEMES）ので組に入れない
export const ALL_PAIRS = ['light:frame', 'dark:frame', 'solarized-osaka:frame', 'solarized-okinawa:frame', 'ledger:frame', 'light:block', 'dark:block'];

const args = process.argv.slice(2);
const opt = (name, dflt) => {
  const i = args.indexOf(name);
  return i >= 0 ? args[i + 1] : dflt;
};
const pairs = (opt('--pairs', null)?.split(',') ?? ALL_PAIRS).map((p) => p.trim()).filter(Boolean);
const jobs = Number(opt('--jobs', '3'));
const out = outDir(args, tmpdir());
removeOutDirOnExit(args, out);
// 撮る拡大率（既定は common.cjs の 1。関門は 1 で回す）。子のプロセス（electron.cjs・gpui.mjs）には環境変数で渡す
if (opt('--scale', null) != null) process.env.JADE_PARITY_SCALE = opt('--scale', null);
const { SCALE } = createRequire(import.meta.url)('./common.cjs');
const jade = process.env.JADE_ELECTRON_REPO ?? 'C:\\projects\\Jade';

if (!existsSync(join(jade, 'test', 'e2e', 'lib.js'))) {
  console.log(`Electron 版が無いので、字の突き合わせは回しません（${jade}。JADE_ELECTRON_REPO で場所を指せます）`);
  process.exit(0);
}
mkdirSync(out, { recursive: true });
// アプリを回すときは、PC 全体の「全部の回し」の枠（E2E の全部と分け合う。tools/e2e/lib.mjs の takeRunSlot）を取ってから。
//   枠はこのプロセスが終わると外れる
if (!args.includes('--reuse')) await takeRunSlot(`字の突き合わせ（${ROOT}）`);

// 子のプロセスを回し、終わるのを待つ（出力は、失敗したときだけ出す）。PAIR_TIMEOUT を過ぎたら止めて落とす
const run = (file, argv) =>
  new Promise((ok, ng) => {
    const p = spawn(process.execPath, [file, ...argv], { cwd: ROOT, stdio: ['ignore', 'pipe', 'pipe'] });
    let log = '';
    const timer = setTimeout(() => {
      p.kill();
      ng(new Error(`${file} ${argv.join(' ')} が ${PAIR_TIMEOUT / 1000} 秒で終わらないので止めました\n${log}`));
    }, PAIR_TIMEOUT);
    p.stdout.on('data', (d) => (log += d));
    p.stderr.on('data', (d) => (log += d));
    p.on('exit', (code) => {
      clearTimeout(timer);
      code === 0 ? ok(log) : ng(new Error(`${file} ${argv.join(' ')} が終了コード ${code} で終わりました\n${log}`));
    });
  });

// 1 組を回す（両方の版を同時に）。返す値: { pair, result }
async function one(pair) {
  const [theme, shape] = pair.split(':');
  const e = join(out, `e-${theme}-${shape}.json`);
  const g = join(out, `g-${theme}-${shape}.json`);
  const t0 = Date.now();
  if (!(args.includes('--reuse') && existsSync(e) && existsSync(g))) {
    await Promise.all([run(join(HERE, 'electron.cjs'), [jade, ROOT, theme, shape, e]), run(join(HERE, 'gpui.mjs'), [theme, shape, g])]);
  }
  const E = JSON.parse(readFileSync(e, 'utf8'));
  const G = JSON.parse(readFileSync(g, 'utf8'));
  // 決めた拡大率で撮れていなければ、比べずに落とす（字の位置の刻みが変わり、結果が画面の拡大率で変わる）
  const bad = scaleProblems(E, G, SCALE);
  if (bad.length) throw new Error(`${pair}: 決めた拡大率で撮れていません\n${bad.join('\n')}`);
  const result = compareScenes(E, G, { config: pair, offsetRows });
  result.offsetProblems = offsetProblems(pair, result.offsets, offsetRows);
  console.log(`${pair}: ${Math.round((Date.now() - t0) / 1000)} 秒`);
  // 区域のずれ（字で当たった物の中央値。位置で当てる物を、これだけずらして当て直す。数が 3 未満の区域はずらさない）。レビューで読めるよう 1 行に
  const REGION_NAME = { side: 'サイドバー', 'side-list': 'サイドバーの一覧', 'side-status': 'ステータスの欄', 'side-tag': 'タグの欄', 'side-fav': 'お気に入り', 'side-head': 'サイドバーの頭', tabs: 'タブの段', body: '本文', info: '情報パネル', status: 'ステータスの帯', toast: 'お知らせ', top: '前のタイトルバー' };
  const shown = Object.entries(result.offsets)
    .map(([scene, by]) => `${scene} ${Object.entries(by).map(([r, [dx, dy, n]]) => `${REGION_NAME[r] ?? r} Δx ${dx}・Δy ${dy}（${n}）`).join('・')}`)
    .join(' ／ ');
  console.log(`${pair}: 区域のずれ: ${shown}`);
  return { pair, result };
}

const results = [];
const queue = [...pairs];
await Promise.all(
  Array.from({ length: Math.min(jobs, queue.length) }, async () => {
    while (queue.length) results.push(await one(queue.shift()));
  }),
);
results.sort((a, b) => pairs.indexOf(a.pair) - pairs.indexOf(b.pair));

const rows = existsSync(TABLE) ? parseTable(readFileSync(TABLE, 'utf8')) : [];
const missingRows = existsSync(MISSING) ? parseMissing(readFileSync(MISSING, 'utf8')) : [];
const overrides = existsSync(OVERRIDES) ? parseOverridesTsv(readFileSync(OVERRIDES, 'utf8')) : [];
let missingCount = 0;
let offsetCount = 0;
const offsetUsed = new Set(); // 使われた区域のずれの表の行
const offsetDrafts = []; // --draft の区域のずれの表の行
// 組ごとの見つからない物（違いの表の当たらなかった行を、見つからないだけかで分ける。--draft の見つからない物の表の行）
const missingByPair = {};
const used = new Set();
let unknownCount = 0;
const drafts = new Map(); // 種類・対象・項目 → [{ config, scene, electron, gpui }]
for (const { pair, result } of results) {
  const { counts, diffs, missing } = result;
  missingByPair[pair] = missing;
  const problems = missingProblems(pair, missing, missingRows);
  missingCount += problems.length;
  for (const p of problems) console.log(`  見つからない物: ${p}`);
  // 区域のずれが、区域のずれの表の幅を出た・表に無い区域がずれた
  offsetCount += result.offsetProblems.length;
  for (const l of offsetRowsUsed(pair, result.offsets, offsetRows)) offsetUsed.add(l);
  for (const p of result.offsetProblems) console.log(`  区域のずれ: ${pair}: ${p}`);
  if (args.includes('--draft')) {
    for (const [scene, by] of Object.entries(result.offsets)) {
      for (const [region, [dx, dy, n]] of Object.entries(by)) {
        if (n >= 3 && (Math.abs(dx) > 3 || Math.abs(dy) > 3)) offsetDrafts.push([pair, scene, region, `Δx ${dx - 3}〜${dx + 3}・Δy ${dy - 3}〜${dy + 3}`, '（理由）'].join('\t'));
      }
    }
  }
  const { unknown, used: u, overridden } = applyTable(diffs, pair, rows, overrides);
  for (const l of u) used.add(l);
  unknownCount += unknown.length;
  console.log(
    `${pair}: 字 ${counts.texts}（同じ ${counts.textSame}・見つからない ${counts.textMissing}・遠くで合わせた ${counts.textFar}）・アイコン ${counts.icons}（同じ ${counts.iconSame}・見つからない ${counts.iconMissing}）・箱 ${counts.boxes}（同じ ${counts.boxSame}・見つからない ${counts.boxMissing}）・違い ${diffs.length}（表に無い ${unknown.length}・上書きで通した ${overridden}）`,
  );
  for (const d of unknown) {
    console.log(`  表に無い違い: ${d.scene} ${d.kind}「${d.subject}」の${d.prop} Electron ${d.electron} → jade-rs ${d.gpui}（${d.where}）`);
    const k = [d.kind, d.subject, d.prop].join('\t');
    if (!drafts.has(k)) drafts.set(k, []);
    drafts.get(k).push({ config: pair, scene: d.scene, electron: d.electron, gpui: d.gpui });
  }
  if (args.includes('--report')) {
    for (const d of diffs.filter((x) => !unknown.includes(x))) console.log(`  表にある違い: ${d.scene} ${d.kind}「${d.subject}」の${d.prop} ${d.electron} → ${d.gpui}`);
    for (const m of missing) console.log(`  見つからない${m.kind}: ${m.scene}「${m.subject}」（${m.where}）`);
  }
}
if (args.includes('--draft') && drafts.size) {
  console.log('\n表に足す行の下書き（理由を書いて docs/parity-text.tsv に足す）:');
  for (const line of draftRows(drafts, pairs)) console.log(line);
}
if (args.includes('--draft')) {
  console.log('\n見つからない物の表（今の物。docs/parity-text-missing.tsv）:');
  for (const line of missingDraft(missingByPair, pairs)) console.log(line);
}
// 見つからない物の表の下書き（見出しから）。組・場面・種類・対象ごとに数え、全部の組を回して 7 組とも同じ数なら組を * にする。
//   理由は、前の表の同じ行（組・場面・種類・対象）から引き継ぐ
function missingDraft(byPair, pairs) {
  const count = new Map(); // 場面・種類・対象 → Map(組 → 数)
  for (const [pair, list] of Object.entries(byPair)) {
    for (const m of list) {
      const k = [m.scene, m.kind, stableSubject(m.subject)].join('\t');
      if (!count.has(k)) count.set(k, new Map());
      count.get(k).set(pair, (count.get(k).get(pair) ?? 0) + 1);
    }
  }
  const reasonOf = (config, k) => missingRows.find((r) => r.config === config && [r.scene, r.kind, stableSubject(r.subject)].join('\t') === k)?.reason ?? '';
  const everyPair = pairs.length === ALL_PAIRS.length;
  const out = [MISSING_COLUMNS.join('\t')];
  for (const [k, per] of [...count].sort(([a], [b]) => a.localeCompare(b))) {
    const ns = new Set(per.values());
    if (everyPair && per.size === pairs.length && ns.size === 1) out.push(['*', k, [...ns][0], reasonOf('*', k)].join('\t'));
    else for (const p of pairs.filter((p) => per.has(p))) out.push([p, k, per.get(p), reasonOf(p, k) || reasonOf('*', k)].join('\t'));
  }
  return out;
}
// 表に足す行の下書き。同じ（種類・対象・項目・値）の違いを 1 つにまとめる: 場面が 2 つ以上なら *、全部の組で出たなら組を *
//   （でなければ組ごとの行）。値（Electron・jade-rs）は必ず書く（組で違う値は、別の行になる）
function draftRows(drafts, pairs) {
  const out = [];
  const everyPair = pairs.length === ALL_PAIRS.length;
  for (const [k, list] of drafts) {
    const byValue = new Map();
    for (const x of list) {
      const v = [x.electron, x.gpui].join('\t');
      if (!byValue.has(v)) byValue.set(v, []);
      byValue.get(v).push(x);
    }
    for (const [v, xs] of byValue) {
      const scenes = new Set(xs.map((x) => x.scene));
      const configs = new Set(xs.map((x) => x.config));
      const scene = scenes.size > 1 ? '*' : xs[0].scene;
      for (const c of everyPair && configs.size === pairs.length ? ['*'] : [...configs]) out.push([c, scene, k, v, '未判断', '', '（理由）'].join('\t'));
    }
  }
  return out;
}

// 全部の組を回したときだけ、どの違いにも当たらなかった表の行を落とす（一部の組だけでは、当たらない行があってよい）
const all = ALL_PAIRS.every((p) => pairs.includes(p));
const unused = all ? rows.filter((r) => !used.has(r.line)) : [];
// その字がいま見つからないだけの行は、直ったとはしない（差は残っている見込み。見つからない物の表が見張る）
const hidden = unused.filter((r) => hiddenByMissing(r, missingByPair));
const stale = unused.filter((r) => !hidden.includes(r));
for (const r of hidden) console.log(`表の ${r.line} 行目は、字が見つからないので当たりませんでした（差は隠れているだけ）: ${[r.config, r.scene, r.kind, r.subject, r.prop].join(' / ')}`);
for (const r of stale) console.log(`表の ${r.line} 行目は、どの違いにも当たりませんでした（直ったなら行を消す）: ${[r.config, r.scene, r.kind, r.subject, r.prop].join(' / ')}`);
console.log(`字の突き合わせ: ${results.length} 組・表に無い違い ${unknownCount}${all ? `・当たらなかった表の行 ${stale.length}（見つからないだけの行 ${hidden.length}）` : ''}`);
if (missingCount) console.log(`見つからない物が表と違う: ${missingCount}`);
// 表の状態ごとの数と、その上限（docs/parity-text-states.json）。未判断の行は当たれば通るので、数で見張る
const states = stateCounts(rows);
const limits = existsSync(STATES) ? JSON.parse(readFileSync(STATES, 'utf8')) : {};
const stateIssues = stateProblems(states, limits);
console.log(`表の状態: ${Object.entries(states).map(([k, v]) => `${k} ${v}`).join('・')}（上限: ${Object.entries(limits).map(([k, v]) => `${k} ${v}`).join('・') || '無し'}）`);
for (const p of stateIssues) console.log(`  ${p}`);
if (offsetCount) console.log(`区域のずれが表と違う: ${offsetCount}`);
// 全部の組を回したときだけ、どの場面・区域にも使われなかった区域のずれの表の行を落とす（場面・区域が無くなった・当たりが 3 個未満になった）
const offsetStale = all ? offsetRows.filter((r) => !offsetUsed.has(r.line)) : [];
for (const r of offsetStale) console.log(`区域のずれの表の ${r.line} 行目は、どの場面・区域にも使われませんでした（場面・区域が無くなった・当たりが減ったなら行を消す）: ${[r.config, r.scene, r.region].join(' / ')}`);
if (offsetDrafts.length) console.log(`区域のずれの表の行の下書き（docs/parity-text-offsets.tsv）:\n${offsetDrafts.join('\n')}`);
process.exit(unknownCount || stale.length || missingCount || offsetCount || offsetStale.length || stateIssues.length ? 1 : 0);
