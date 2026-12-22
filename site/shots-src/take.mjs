// ホームページの絵を、Rust 版 Jade から撮る（窓を出さずに動かす E2E の仕組みを使う。画面にもキーボードにも触らない）。
//   take.ps1（本物の窓を drive.ps1 で動かす。1 枚 1〜2 分、撮る間は画面を使う）の代わり。出る絵は同じ窓の中身（拡大率 1.25）。
//   ページは見る人の明暗に合わせる（2026-12-22）ので、どの絵も <名前>.png（Dark）と <名前>-light.png（Light）の 2 枚を撮る（hero は Dark だけ）。
//   使い方: node site/shots-src/take.mjs [名前,…]   （名前は下の SHOTS。cmd は cmd-0〜cmd-3 を、readme は README.md の 2 枚をまとめて撮る）
import { readFileSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const HERE = dirname(fileURLToPath(import.meta.url));
const REPO = join(HERE, '..', '..');
const OUT = join(REPO, 'site', 'public', 'shots');
const { App } = await import(pathToFileURL(join(REPO, 'tools', 'e2e', 'lib.mjs')).href);
const { findByText } = await import('../demo/check/rust-scenes.mjs');
const { encodeRgbaPng } = await import(pathToFileURL(join(REPO, 'tools', 'bench-image-lib.mjs')).href);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

// 絵ごとの、開いた後の 1 手（窓の大きさなどの設定は ui-<名前>.json）
const diagram = async (app) => {
  await app.openMemo('デプロイの流れ');
  await sleep(3500);
};
const tag = async (app) => {
  await app.click('#tag-head');
  await sleep(400);
  await app.click(await findByText(app, 'tag-', 'infra'));
};
const vars = async (app) => {
  const copy = (await app.elements('code-copy-')).find((e) => e.visible);
  await app.click(`#${copy.path}`);
  await app.target('#vars-dialog');
};
const SHOTS = { fig: null, 'fig-diagram': diagram, 'fig-tag': tag, 'fig-vars': vars, 'vars-filled': vars, 'phone-fig': null, hero: null };

async function shoot(app, name, dir = OUT) {
  await app.hover(name.startsWith('cmd') ? 300 : 160, 18); // 一番上の段の、部品の無い所（図の「クリックで編集」などを出さない）
  await sleep(500);
  const [w, h] = (await app.state()).viewport;
  const p = await app.pixels({ x: 0, y: 0, w, h });
  for (let i = 3; i < p.data.length; i += 4) p.data[i] = 255;
  writeFileSync(join(dir, `${name}.png`), encodeRgbaPng(p.w, p.h, p.data));
  console.log(`${name}: ${p.w}×${p.h}（窓 ${w}×${h}）`);
}

async function launch(ui, appearance, opts) {
  const { window: win, prefs, ...uiState } = JSON.parse(readFileSync(join(HERE, ui), 'utf8'));
  const app = await App.launch({ ...opts, uiState, prefs: { ...prefs, appearance } });
  await app.resize(win.w, win.h);
  await sleep(500);
  return app;
}

const want = process.argv[2]?.split(',') ?? [...Object.keys(SHOTS), 'cmd', 'readme'];
// readme: ルートの README.md の 2 枚（docs/screenshots）。明るいメモと、情報パネルを開いた暗い図のメモ
if (want.includes('readme')) {
  const dir = join(REPO, 'docs', 'screenshots');
  for (const [file, look, memo, showPanel] of [['memo-light', 'light', 'DB のバックアップ手順', false], ['diagram-dark', 'dark', 'デプロイの流れ', true]]) {
    const app = await App.launch({ roots: [{ name: 'Vault', fixture: join(dir, 'vault') }], uiState: { showPanel }, prefs: { appearance: look, windowGlass: false, hotkey: '', captureHotkey: '' } });
    try {
      await app.quickOpen(memo);
      await sleep(4000);
      await shoot(app, file, dir);
    } finally {
      await app.kill();
    }
  }
}
for (const name of want.filter((n) => n !== 'readme')) for (const look of name === 'hero' ? ['dark'] : ['dark', 'light']) {
  const tail = look === 'light' ? '-light' : '';
  if (name === 'cmd') {
    const lines = readFileSync(join(HERE, 'cmd', '作業メモ.md'), 'utf8').split(/\r?\n/).filter(Boolean);
    const text = (n) => lines.slice(0, n).join('\r\n') + '\r\n';
    const app = await launch('cmd/ui.json', look, { files: { '作業メモ.md': text(1) } });
    try {
      await app.quickOpen('作業メモ');
      for (let n = 1; n <= lines.length; n++) {
        if (n > 1) app.write('作業メモ.md', text(n)); // echo >> と同じく、外から足して Jade に読み直させる
        await app.waitFor((s) => s.doc?.text.trimEnd().split('\n').length === n, { message: `${n} 行目を読み直さない` });
        await app.key('Ctrl+End');
        await shoot(app, `cmd-${n - 1}${tail}`);
      }
    } finally {
      await app.kill();
    }
    continue;
  }
  if (!(name in SHOTS)) throw new Error(`知らない絵: ${name}（${[...Object.keys(SHOTS), 'cmd'].join('・')}）`);
  const app = await launch(`ui-${name}.json`, look, { roots: [{ name: 'Vault', fixture: join(REPO, 'docs', 'screenshots', 'vault') }] });
  try {
    await app.quickOpen('DB のバックアップ手順');
    await sleep(1200);
    await SHOTS[name]?.(app);
    await sleep(500);
    await shoot(app, name + tail);
  } finally {
    await app.kill();
  }
}
