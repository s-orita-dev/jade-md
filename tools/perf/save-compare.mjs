// 保存を裏へ出す前と後の、速さと手ざわりを、同じ回に交互に測って比べる（R162 の 3）。
//   - 打鍵 → 描くまで（timed。処理 + その後の 1 コマ。ms）
//   - 遅いディスク（JADE_E2E_SLOW_DISK_MS、既定 300ms）での、Ctrl+S・自動保存・ステータスの変更の間の、画面のスレッドの止まり（ms）
//   起動ごとに、2 つの版を交互に（前・後・前・後…）起動して測る（PC の混み具合の揺れを、両方に同じだけ載せる）。
//   使い方: node tools/perf/save-compare.mjs --before <前の exe> --after <後の exe> [--rounds 3] [--n 10]
//   出力: 項目ごとの、前・後の中央値と遅い側（95%）
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const SELF = fileURLToPath(import.meta.url);
const SLOW = process.env.SAVE_COMPARE_SLOW_MS ?? '300';

function arg(name, dflt) {
  const i = process.argv.indexOf(`--${name}`);
  return i < 0 ? dflt : process.argv[i + 1];
}

// ---------- 1 回の起動で測る（子の工程。JADE_E2E_EXE で版を選ぶ） ----------
async function measureOnce(n) {
  const { App } = await import('../e2e/lib.mjs');
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  const out = { type: [], save: [], auto: [], status: [], slow: [] };
  // 100ms を超えた止まりは、その間の画面のスレッドの仕事の内訳も残す（遅い側の理由を数で見るため）
  const { stallSpans } = await import('../e2e/random/app.mjs');
  const stallOf = async (what) => {
    const st = await app.send('stall', { reset: true, detail: true });
    if (st.ms > 100) out.slow.push(`${what} ${st.ms.toFixed(0)}ms${stallSpans(st)}`);
    return st.ms;
  };
  const app = await App.launch({
    files: { 'メモ.md': `# メモ\n${'本文の行です。\n'.repeat(40)}` },
    env: { JADE_E2E_SLOW_DISK_MS: SLOW },
    prefs: { autoSave: true, autoSaveDelay: 0.5 },
  });
  try {
    await app.openMemo('メモ', 'vault/メモ.md');
    await app.key('Ctrl+End');
    const settled = () => app.waitFor((s) => s.doc && !s.doc.dirty, { timeout: 15000, message: '保存が済む' });
    // 打鍵 → 描くまで（保存が終わって落ち着いた所で）
    await sleep(1500);
    for (let i = 0; i < n; i++) {
      const t = await app.send('timed', { inner: { cmd: 'text', text: 'あ' } });
      if (t.draw_us == null) throw new Error('打鍵で描き直しが無い');
      out.type.push((t.handle_us + t.draw_us) / 1000);
    }
    await settled();
    for (let i = 0; i < n; i++) {
      // Ctrl+S: 打ってすぐ保存する（自動保存が走る前に）
      await sleep(1500);
      await app.type('s');
      await app.stall();
      await app.key('Ctrl+S');
      await settled();
      await sleep(600);
      out.save.push(await stallOf('save'));
      // 自動保存: 打ってから、自動保存が書き終えるまで
      await sleep(1500);
      await app.stall();
      await app.type('a');
      await sleep(600);
      await settled();
      await sleep(600);
      out.auto.push(await stallOf('auto'));
      // ステータスの変更
      await sleep(1500);
      const before = app.file('メモ.md');
      await app.stall();
      await app.command(`このメモのステータス: ${i % 2 ? '完了' : '保留'}`);
      await app.waitFile('メモ.md', (t) => t != null && t !== before, { timeout: 15000 });
      await sleep(600);
      out.status.push(await stallOf('status'));
    }
  } finally {
    await app.close();
  }
  return out;
}

if (process.argv.includes('--child')) {
  const r = await measureOnce(Number(arg('n', 10)));
  process.stdout.write(`RESULT ${JSON.stringify(r)}\n`);
  process.exit(0);
}

// ---------- 親: 版を交互に起動して集める ----------
const builds = { 前: arg('before'), 後: arg('after') };
if (!builds.前 || !builds.後) throw new Error('--before と --after に、比べる exe を渡してください');
const rounds = Number(arg('rounds', 3));
const n = Number(arg('n', 10));
const all = { 前: { type: [], save: [], auto: [], status: [] }, 後: { type: [], save: [], auto: [], status: [] } };
for (let r = 0; r < rounds; r++) {
  // 回ごとに順を入れ替える（先に起動した方だけが冷えたディスク・混み具合を受けないように）
  const order = r % 2 ? ['後', '前'] : ['前', '後'];
  for (const which of order) {
    const res = spawnSync(process.execPath, [SELF, '--child', '--n', String(n)], {
      env: { ...process.env, JADE_E2E_EXE: builds[which] },
      encoding: 'utf8',
      maxBuffer: 64 * 1024 * 1024,
    });
    const line = (res.stdout ?? '').split('\n').find((l) => l.startsWith('RESULT '));
    if (!line) throw new Error(`${which} の測りが失敗しました（${r + 1} 回目）:\n${res.stdout}\n${res.stderr}`);
    const got = JSON.parse(line.slice('RESULT '.length));
    for (const k of Object.keys(got)) {
      if (k === 'slow') for (const line of got.slow) console.error(`${which}: ${line}`);
      else all[which][k].push(...got[k]);
    }
    console.error(`${r + 1}/${rounds} 回目 ${which}: 済み`);
  }
}

const pct = (xs, p) => {
  const s = [...xs].sort((a, b) => a - b);
  return s[Math.min(s.length - 1, Math.ceil((p / 100) * s.length) - 1)];
};
const LABEL = {
  type: '打鍵 → 描くまで（ms）',
  save: `Ctrl+S の止まり（ディスク ${SLOW}ms。ms）`,
  auto: `自動保存の止まり（ディスク ${SLOW}ms。ms）`,
  status: `ステータスの変更の止まり（ディスク ${SLOW}ms。ms）`,
};
console.log(`| 項目 | 前 中央値 | 前 95% | 後 中央値 | 後 95% | 数 |`);
console.log(`|---|---|---|---|---|---|`);
for (const k of Object.keys(LABEL)) {
  const [b, a] = [all.前[k], all.後[k]];
  console.log(`| ${LABEL[k]} | ${pct(b, 50).toFixed(1)} | ${pct(b, 95).toFixed(1)} | ${pct(a, 50).toFixed(1)} | ${pct(a, 95).toFixed(1)} | ${b.length}・${a.length} |`);
}
