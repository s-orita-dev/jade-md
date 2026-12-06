// 1 行がとても長い本文の速さとメモリを測る（「長い行を折り返さない」の設定を足す前後で比べる。docs/PERF.md）。
//   release 版の jade-gpui を、ウィンドウを出さない E2E の起動（tools/e2e/lib.mjs）で動かす。中身は作り物（乱数を使わない）。
//   1 行の長さ（10KB・100KB・1MB）と中身の種類（字だけ・コードブロックの中・リンクやタグ入り）の組ごとに、アプリを起動し直して:
//     - 開く: core.open の処理と、開いた画を描く 1 コマ（e2e/mod.rs の timed。run.mjs と同じ測り方）
//     - 1 字打つ: 長い行の真ん中に「あ」を 1 字ずつ（中央値）
//     - End・Home: 長い行の真ん中から（交互に。中央値）
//     - メモリ: 開いて落ち着いた後の、プロセスの private（MB）
//   時間は「処理（handle）」と「描く（draw）」に分けて出す。どちらが上限を決めているかを見るため。
//   E2E の命令の返事の上限（10 秒）を越えた項目は「> 10s」と出す（測れなかったことを残す）。
//   測る前に、ほかのビルド・E2E が動いていないかを見て、空くまで待つ（run.mjs の waitQuiet。--wait-min 分まで）。
//   待っても混んでいれば、そのまま測り、混んでいた理由を数に添える。
//
//   実行: node tools/perf/long-line.mjs [--sizes 10,100,1000] [--kinds plain,code,links] [--typed 10] [--keys 6] [--wait-min 30] [--json <file>]
//         環境変数 JADE_E2E_EXE で、測る exe を替えられる（tools/e2e/lib.mjs）
import { writeFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { App, processMemory } from '../e2e/lib.mjs';
import { machineLoad, busyReason, waitQuiet } from './run.mjs';

const args = process.argv.slice(2);
const argOf = (name, def) => (args.includes(name) ? args[args.indexOf(name) + 1] : def);
const SIZES_KB = argOf('--sizes', '10,100,1000').split(',').map(Number);
const KINDS = argOf('--kinds', 'plain,code,links').split(',');
const TYPED = Number(argOf('--typed', '10'));
const KEYS = Number(argOf('--keys', '6'));
const JSON_OUT = argOf('--json', null);
const WAIT_MIN = Number(argOf('--wait-min', '30'));
const SETTLE_MS = 1500;

// 繰り返す 1 単位（作り物の文。社内の値・ユーザーのメモの中身は使わない）
const UNITS = {
  plain: '長い行の本文 abc 123 です。',
  code: 'const value_abc = compute(123) + other; ',
  links: '[[メモ3]] と #タグ1 と **太字** と `code` と ',
};

// 1 行が約 `kb` KB（UTF-8 のバイト）の本文と、その長い行の始まり・終わり（UTF-16 の位置）
export function longDoc(kind, kb) {
  const unit = UNITS[kind];
  const bytes = Buffer.byteLength(unit);
  const line = unit.repeat(Math.max(1, Math.round((kb * 1024) / bytes)));
  const head = kind === 'code' ? '# 長い行\n\n```\n' : '# 長い行\n\n';
  const tail = kind === 'code' ? '\n```\n\n後の行\n' : '\n\n後の行\n';
  // 本文（タイトルの行を除く。E2E の select の位置は本文の中の UTF-16）
  const text = `${head}${line}${tail}`;
  const body = text.slice(text.indexOf('\n') + 1);
  const start = body.indexOf(line);
  return { text, start, end: start + line.length, bytes: Buffer.byteLength(line) };
}

const msOf = (t) => ({ handle: t.handle_us / 1000, draw: (t.draw_us ?? 0) / 1000, total: (t.handle_us + (t.draw_us ?? 0)) / 1000 });
const median = (xs) => {
  const s = [...xs].sort((a, b) => a - b);
  return s.length ? s[Math.floor(s.length / 2)] : NaN;
};
const timed = (app, inner) => app.send('timed', { inner });
// 返事が来なければ（10 秒）null
const tryTimed = (app, inner) => timed(app, inner).then(msOf, (e) => (String(e.message).includes('返事がありません') ? null : Promise.reject(e)));
const fmt = (m) => (m == null ? '> 10s' : `${m.total.toFixed(1)}ms（処理 ${m.handle.toFixed(1)}・描く ${m.draw.toFixed(1)}）`);
const medOf = (list) => {
  if (list.some((m) => m == null)) return null;
  return { handle: median(list.map((m) => m.handle)), draw: median(list.map((m) => m.draw)), total: median(list.map((m) => m.total)) };
};

async function measure(kind, kb) {
  const doc = longDoc(kind, kb);
  // 空くまで待ってから測る（WAIT_MIN 分まで。待っても混んでいれば、そのまま測って理由を添える）
  await waitQuiet(WAIT_MIN);
  const load = machineLoad();
  const app = await App.launch({ files: { '長い行.md': doc.text, 'ほか.md': 'ほか\n' } });
  try {
    const open = await tryTimed(app, { cmd: 'core.open', file: 'vault/長い行.md' });
    await new Promise((r) => setTimeout(r, SETTLE_MS));
    const mem = processMemory(app.proc.pid).priv;
    const out = { kind, kb, bytes: doc.bytes, load: busyReason(load) ?? '空き', open, mem, type: null, end: null, home: null };
    if (open == null) return out;
    const mid = doc.start + Math.floor((doc.end - doc.start) / 2);
    await app.select(mid);
    const types = [];
    // 10 秒を超えたら、その先は測らない（返事の無い命令が溜まり、後の数が狂うため）
    for (let i = 0; i < TYPED && !types.includes(null); i++) types.push(await tryTimed(app, { cmd: 'text', text: 'あ' }));
    out.type = medOf(types);
    const ends = [];
    const homes = [];
    for (let i = 0; i < KEYS && !ends.includes(null) && !homes.includes(null); i++) {
      await app.select(mid);
      ends.push(await tryTimed(app, { cmd: 'key', keys: 'end' }));
      await app.select(mid);
      homes.push(await tryTimed(app, { cmd: 'key', keys: 'home' }));
    }
    out.end = medOf(ends);
    out.home = medOf(homes);
    out.memAfter = processMemory(app.proc.pid).priv;
    return out;
  } finally {
    await app.kill();
  }
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const rows = [];
  for (const kb of SIZES_KB) {
    for (const kind of KINDS) {
      const r = await measure(kind, kb);
      rows.push(r);
      // 途中で止められても、そこまでの数を残す
      if (JSON_OUT) writeFileSync(JSON_OUT, JSON.stringify(rows, null, 2));
      console.log(
        `${kind.padEnd(5)} ${String(kb).padStart(4)}KB  開く ${fmt(r.open)}  1 字 ${fmt(r.type)}  End ${fmt(r.end)}  Home ${fmt(r.home)}  メモリ ${r.mem}MB→${r.memAfter ?? '-'}MB  [${r.load}]`,
      );
    }
  }
  if (JSON_OUT) writeFileSync(JSON_OUT, JSON.stringify(rows, null, 2));
}
