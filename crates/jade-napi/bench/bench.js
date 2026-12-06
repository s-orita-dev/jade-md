// Electron 版 Jade の読み込み・検索（JavaScript）と、jade-napi を比べる。
//   使い方: npm run bench -- [メモの数（既定 20000）]
//   比べる Vault は target/bench-vault-<数> に作る（2 回目以降は作り直さない）。
//
//   JavaScript 側は、Electron 版の main/vault.js（scanRoot・readMemo）の手順を、同じ並列数（32）で再現したもの。
//   文字の読み取り（decodeBuffer）と frontmatter の解析（parseFile）は、Jade の実際のコードを使う（test/jade-ref.js）。
//   検索は、Electron 版の renderer/list.js の「すべて」の条件（小文字にして includes）を再現したもの
'use strict';

const fs = require('fs');
const path = require('path');
const { performance } = require('perf_hooks');
const { scanRoot, Vault } = require('..');
const { jade } = require('../test/jade-ref');

if (!jade) throw new Error('Jade が見つかりません（環境変数 JADE_DIR で場所を指定してください）');

const COUNT = Number(process.argv[2]) || 20000;
const RUNS = 5;
// 内容の作り方を変えたら、名前の v を上げる（古い Vault を使わないように）
const dir = path.join(__dirname, '..', '..', '..', 'target', `bench-vault-v2-${COUNT}`);

// ---------- Vault を作る（決まった内容。乱数の種を固定） ----------
function generate() {
  if (fs.existsSync(path.join(dir, '.done'))) return;
  fs.rmSync(dir, { recursive: true, force: true });
  // mulberry32（単純な線形合同法は下位ビットの周期が短く、リンク先が一部のメモに偏るため）
  let seed = 42;
  const rand = (n) => {
    seed = (seed + 0x6d2b79f5) | 0;
    let x = Math.imul(seed ^ (seed >>> 15), 1 | seed);
    x = (x + Math.imul(x ^ (x >>> 7), 61 | x)) ^ x;
    return ((x ^ (x >>> 14)) >>> 0) % n;
  };
  const words = ['サーバー', '手順', '障害', '設定', 'ログ', 'データベース', 'ネットワーク', '確認', '対応', 'リリース', 'deploy', 'config', 'error', 'timeout'];
  const tags = ['infra', 'infra/db', 'infra/net', 'todo', '要確認', '手順', 'release', 'meeting'];
  for (let i = 0; i < COUNT; i++) {
    const folder = `f${String(i % 100).padStart(2, '0')}/g${i % 7}`;
    const lines = [];
    if (i % 3 === 0) lines.push('---', `tags: [${tags[rand(tags.length)]}, ${tags[rand(tags.length)]}]`, `status: ${['active', 'done', 'on-hold'][rand(3)]}`, '---');
    lines.push(`# メモ ${i}`, '');
    for (let p = 0; p < 12; p++) {
      const ws = Array.from({ length: 8 }, () => words[rand(words.length)]).join(' ');
      lines.push(`- ${ws} #${tags[rand(tags.length)]} [[memo-${rand(COUNT)}]]`);
    }
    if (i % 4 === 0) lines.push('', '```sql', 'select * from t where id = 1;', '```');
    const full = path.join(dir, folder, `memo-${i}.md`);
    fs.mkdirSync(path.dirname(full), { recursive: true });
    fs.writeFileSync(full, lines.join(i % 5 === 0 ? '\r\n' : '\n'));
  }
  fs.writeFileSync(path.join(dir, '.done'), '');
}

// ---------- Electron 版の読み込みの再現 ----------
async function mapLimit(items, limit, fn) {
  const out = new Array(items.length);
  let next = 0;
  const worker = async () => {
    while (next < items.length) {
      const i = next++;
      out[i] = await fn(items[i]);
    }
  };
  await Promise.all(Array.from({ length: Math.min(limit, items.length) }, worker));
  return out;
}

async function jsScan(root, name) {
  const found = [];
  const walk = async (d, vdir) => {
    const ents = await fs.promises.readdir(d, { withFileTypes: true });
    const subs = [];
    for (const ent of ents) {
      if (ent.name.startsWith('.') || /^node_modules$/i.test(ent.name)) continue;
      if (ent.isDirectory() && ent.name === 'images') continue;
      const full = path.join(d, ent.name);
      const vpath = `${vdir}/${ent.name}`;
      if (ent.isDirectory()) subs.push([full, vpath]);
      else if (ent.isFile() && path.extname(ent.name).toLowerCase() === '.md') found.push([vpath, full]);
    }
    await mapLimit(subs, 32, ([f, v]) => walk(f, v));
  };
  await walk(root, name);
  const stats = await mapLimit(found, 32, ([, full]) => fs.promises.stat(full));
  return mapLimit(
    found.map((f, i) => [...f, stats[i]]).filter(([, , st]) => st.size <= 5 * 1024 * 1024),
    32,
    async ([vpath, full, st]) => {
      const { text, broken } = jade.decodeBuffer(await fs.promises.readFile(full));
      const { meta, body } = jade.parseFile(text);
      return { file: vpath, folder: vpath.slice(0, vpath.lastIndexOf('/')), title: path.basename(full, path.extname(full)), body, meta, updated: st.mtimeMs, broken };
    }
  );
}

// Electron 版の検索の「すべて」の条件（語はすべて含む）。小文字の文字はメモごとに覚えておく（lowerCache と同じ）
function jsSearch(memos, cache, terms) {
  return memos.filter((m) => {
    let all = cache.get(m);
    if (!all) cache.set(m, (all = `${m.folder} ${m.title} `.toLowerCase() + m.body.toLowerCase()));
    return terms.every((t) => all.includes(t));
  });
}

// ---------- 計る ----------
const median = (xs) => [...xs].sort((a, b) => a - b)[Math.floor(xs.length / 2)];
async function time(fn) {
  const ms = [];
  let result;
  for (let i = 0; i < RUNS; i++) {
    const t = performance.now();
    result = await fn();
    ms.push(performance.now() - t);
  }
  return { ms: median(ms), result };
}

(async () => {
  let t = performance.now();
  generate();
  console.log(`Vault: ${dir}（${COUNT} 件。用意に ${(performance.now() - t).toFixed(0)}ms）`);
  console.log(`各 ${RUNS} 回の中央値（ファイルは OS のキャッシュに載った状態）\n`);

  // 交互に計る（OS のキャッシュ・ウイルス対策ソフトの検査の影響を、片方だけが受けないように）
  const jsMs = [];
  const rsMs = [];
  let js;
  let rs;
  for (let i = 0; i < RUNS; i++) {
    let t0 = performance.now();
    js = { result: await jsScan(dir, 'B') };
    jsMs.push(performance.now() - t0);
    t0 = performance.now();
    rs = { result: await scanRoot(dir, 'B') };
    rsMs.push(performance.now() - t0);
  }
  js.ms = median(jsMs);
  rs.ms = median(rsMs);
  if (js.result.length !== rs.result.memos.length) throw new Error(`件数が違います: JS ${js.result.length} / Rust ${rs.result.memos.length}`);
  // 中身も同じか（並び順は違うので仮想パスで突き合わせる）
  const byFile = new Map(rs.result.memos.map((m) => [m.file, m]));
  for (const m of js.result) {
    const r = byFile.get(m.file);
    if (!r || r.body !== m.body || JSON.stringify(Object.entries(r.meta).sort()) !== JSON.stringify(Object.entries(m.meta).sort())) throw new Error(`中身が違います: ${m.file}`);
  }

  const cache = new Map();
  t = performance.now();
  jsSearch(js.result, cache, ['x']); // 1 回目の検索（全メモを小文字にする）
  const jsFirstMs = performance.now() - t;
  const build = await time(() => new Vault(rs.result.memos));
  const vault = build.result;

  const row = (label, a, b) => console.log(`${label.padEnd(30)} ${a.padStart(10)} ${b.padStart(10)}`);
  row('', 'Electron版', 'jade-napi');
  row('読み込み（走査・解析）', `${js.ms.toFixed(0)}ms`, `${rs.ms.toFixed(0)}ms`);
  row('検索の前準備', `${jsFirstMs.toFixed(0)}ms *1`, `${build.ms.toFixed(0)}ms *2`);
  // ほとんどのメモに一致する語と、少しのメモにだけ一致する語
  for (const q of ['サーバー 障害 timeout', '[[memo-12345]]']) {
    const terms = q.toLowerCase().split(' ');
    const jsr = await time(() => jsSearch(js.result, cache, terms));
    const rsr = await time(() => vault.search(q));
    if (rsr.result.files.length !== jsr.result.length) throw new Error(`検索の件数が違います（${q}）: JS ${jsr.result.length} / Rust ${rsr.result.files.length}`);
    row(`検索 "${q}"（${jsr.result.length} 件）`, `${jsr.ms.toFixed(1)}ms`, `${rsr.ms.toFixed(1)}ms`);
  }
  row('タグの集計', '-', `${(await time(() => vault.tagSummary())).ms.toFixed(1)}ms`);
  row('バックリンク（1 件）', '-', `${(await time(() => vault.backlinks('B/f00/g0/memo-0.md'))).ms.toFixed(2)}ms`);
  console.log('');
  console.log('*1 1 回目の検索（全メモを小文字にする時間を含む）');
  console.log('*2 Vault の作成（小文字・タグ・コード・リンクをまとめて求める。JavaScript への受け渡しを含む）');
})().catch((e) => {
  console.error(e);
  process.exitCode = 1;
});
