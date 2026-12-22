// ホームページの絵を、Rust 版 Jade から撮る（窓を出さずに動かす E2E の仕組みを使う。画面にもキーボードにも触らない）。
//   take.ps1（本物の窓を drive.ps1 で動かす。1 枚 1〜2 分、撮る間は画面を使う）の代わり。出る絵は同じ窓の中身（拡大率 1.25）。
//   ページは見る人の明暗に合わせる（2026-12-22）ので、どの絵も <名前>.png（Dark）と <名前>-light.png（Light）の 2 枚を撮る（hero は Dark だけ）。
//   使い方: node site/shots-src/take.mjs [名前,…] [--en]   （名前は下の SHOTS。cmd は cmd-0〜cmd-3 を、readme は README の 2 枚をまとめて撮る）
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const HERE = dirname(fileURLToPath(import.meta.url));
const REPO = join(HERE, '..', '..');
// --en: 英語のページ（/en/）の絵。英語の画面で、英語のサンプルの Vault を開いて撮り、shots/en/ に置く
const EN = process.argv.includes('--en');
const args = process.argv.slice(2).filter((a) => a !== '--en');
const OUT = join(REPO, 'site', 'public', 'shots', ...(EN ? ['en'] : []));
const VAULT = join(REPO, 'docs', 'screenshots', EN ? 'vault-en' : 'vault');
const MEMO = EN ? { backup: 'Database backup', release: 'Release flow', log: 'Work log' } : { backup: 'DB のバックアップ手順', release: 'デプロイの流れ', log: '作業メモ' };
mkdirSync(OUT, { recursive: true });
const { App } = await import(pathToFileURL(join(REPO, 'tools', 'e2e', 'lib.mjs')).href);
const { findByText } = await import('../demo/check/rust-scenes.mjs');
const { encodeRgbaPng } = await import(pathToFileURL(join(REPO, 'tools', 'bench-image-lib.mjs')).href);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

// 絵ごとの、開いた後の 1 手（窓の大きさなどの設定は ui-<名前>.json）
const diagram = async (app) => {
  await app.openMemo(MEMO.release);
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
  const app = await App.launch({ ...opts, uiState, prefs: { ...prefs, appearance, ...(EN ? { language: 'en' } : {}) } });
  await app.resize(win.w, win.h);
  await sleep(500);
  return app;
}

const want = args[0]?.split(',') ?? (EN ? ['fig', 'fig-diagram', 'vars-filled', 'phone-fig', 'hero', 'cmd'] : [...Object.keys(SHOTS), 'cmd', 'readme']);
// readme: ルートの README の 2 枚（docs/screenshots）。明るいメモと、情報パネルを開いた暗い図のメモ。README.ja.md の絵は <名前>.png、README.md（英語。--en）の絵は <名前>-en.png
if (want.includes('readme')) {
  const dir = join(REPO, 'docs', 'screenshots');
  for (const [file, look, memo, showPanel] of [['memo-light', 'light', MEMO.backup, false], ['diagram-dark', 'dark', MEMO.release, true]]) {
    const app = await App.launch({ roots: [{ name: 'Vault', fixture: VAULT }], uiState: { showPanel }, prefs: { appearance: look, windowGlass: false, hotkey: '', captureHotkey: '', ...(EN ? { language: 'en' } : {}) } });
    try {
      await app.quickOpen(memo);
      await sleep(4000);
      await shoot(app, file + (EN ? '-en' : ''), dir);
    } finally {
      await app.kill();
    }
  }
}
for (const name of want.filter((n) => n !== 'readme')) for (const look of name === 'hero' ? ['dark'] : ['dark', 'light']) {
  const tail = look === 'light' ? '-light' : '';
  if (name === 'cmd') {
    const lines = readFileSync(join(HERE, 'cmd', `${MEMO.log}.md`), 'utf8').split(/\r?\n/).filter(Boolean);
    const text = (n) => lines.slice(0, n).join('\r\n') + '\r\n';
    const app = await launch('cmd/ui.json', look, { files: { [`${MEMO.log}.md`]: text(1) } });
    try {
      await app.quickOpen(MEMO.log);
      for (let n = 1; n <= lines.length; n++) {
        if (n > 1) app.write(`${MEMO.log}.md`, text(n)); // echo >> と同じく、外から足して Jade に読み直させる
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
  const app = await launch(`ui-${name}.json`, look, { roots: [{ name: 'Vault', fixture: VAULT }] });
  try {
    await app.quickOpen(MEMO.backup);
    await sleep(1200);
    await SHOTS[name]?.(app);
    await sleep(500);
    await shoot(app, name + tail);
  } finally {
    await app.kill();
  }
}
