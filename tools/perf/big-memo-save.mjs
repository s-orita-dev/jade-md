// 数 MB のメモで、打鍵 → 描くまで・保存（Ctrl+S）の止まりと書き終えるまで・メモリを 1 回測る（R162 の 3）。
//   使い方: node tools/perf/big-memo-save.mjs [--mb 5,10] [--exe <exe>]（--exe は JADE_E2E_EXE と同じ。比べるときに）

function arg(name, dflt) {
  const i = process.argv.indexOf(`--${name}`);
  return i < 0 ? dflt : process.argv[i + 1];
}
const exe = arg('exe', null);
if (exe) process.env.JADE_E2E_EXE = exe;
// lib.mjs は読み込んだときに JADE_E2E_EXE を読むので、--exe を入れた後に読む
const { App, processMemory } = await import('../e2e/lib.mjs');
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

for (const mb of arg('mb', '5,10').split(',').map(Number)) {
  const line = '本文の行です。日本語と English が混ざった、ふつうの長さの行。\n';
  const body = `# 大きなメモ\n${line.repeat(Math.ceil((mb * 1024 * 1024) / Buffer.byteLength(line)))}`;
  const app = await App.launch({ files: { '大きなメモ.md': body } });
  try {
    await app.openMemo('大きなメモ', 'vault/大きなメモ.md');
    await app.key('Ctrl+End');
    await sleep(1500);
    const types = [];
    for (let i = 0; i < 20; i++) {
      const t = await app.send('timed', { inner: { cmd: 'text', text: 'あ' } });
      types.push((t.handle_us + t.draw_us) / 1000);
    }
    types.sort((a, b) => a - b);
    await sleep(1500);
    await app.stall();
    const t0 = Date.now();
    await app.key('Ctrl+S');
    await app.waitFor((s) => s.doc && !s.doc.dirty, { timeout: 60000, message: '保存が済む' });
    const savedMs = Date.now() - t0;
    await sleep(500);
    const stall = await app.stall();
    const mem = await processMemory(app.proc.pid);
    console.log(
      `${mb}MB: 打鍵 → 描く 中央値 ${types[10].toFixed(1)}ms・最大 ${types.at(-1).toFixed(1)}ms／Ctrl+S の止まり ${stall.toFixed(0)}ms・書き終えるまで ${savedMs}ms／メモリ ${JSON.stringify(mem)}`,
    );
  } finally {
    await app.close();
  }
}
