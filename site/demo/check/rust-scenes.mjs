// Rust 版（target\release\jade-gpui.exe）で、動く画面と同じ場面を作る手順。E2E の仕組み（tools\e2e\lib.mjs）で、
// 窓を出さずに起動して動かす（画面の鍵を取らないので、ユーザーが作業していても回せる）。rust-record.mjs が使う。
//   場面の名前は、動く画面の window.jadeDemo.run の名前と同じ（start は初めの画面）。
//   どの場面も、起動し直したアプリで作る（動く画面の reset と同じく、初めの画面から 1 手だけ動かす）
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

export const REPO = resolve(dirname(fileURLToPath(import.meta.url)), '..', '..', '..');
const { App } = await import(pathToFileURL(join(REPO, 'tools', 'e2e', 'lib.mjs')).href);

// 動く画面と同じサンプルの Vault（ルートの名前も同じ Vault）と、初めに開いておくメモ（shim.js の FIRST_MEMO）
export const VAULT = join(REPO, 'docs', 'screenshots', 'vault');
export const FIRST_MEMO = 'Vault/infra/runbook/DB のバックアップ手順.md';
export const DIAGRAM_MEMO = 'Vault/dev/デプロイの流れ.md';
// 撮る窓の中の大きさ（論理ピクセル）。E2E の窓の倍率は 1.25 なので、画像は 1600×1000
export const VIEW = [1280, 800];

// 描き終わるのを待つ（描き直しを 2 回はさむ）
async function settle(app, ms = 300) {
  await app.send('frame');
  await new Promise((r) => setTimeout(r, ms));
  await app.send('frame');
}

// 名前の付いていない行（タグの欄の行など）を、描いた字で探す。id が prefix で始まる要素のうち、字に text を含む最初の物
export async function findByText(app, prefix, text) {
  for (const e of await app.elements(prefix)) {
    if (!e.visible || !e.id.startsWith(prefix)) continue;
    // 描いた字は左から順ではない（描く組ごと）ので、位置で並べてからつなぐ
    const p = await app.painted('#' + e.path);
    const line = p.glyphs.filter((g) => g.font?.text).sort((a, b) => a.bounds[0] - b.bounds[0]).map((g) => g.font.text).join('');
    if (line.includes(text)) return '#' + e.path;
  }
  throw new Error(`「${text}」の行が無い（${prefix}…）`);
}

export const SCENES = {
  // 初めの画面: 起動して、同じメモを Ctrl+P で開き直した所（launchAt。本文にフォーカスがあり、カーソルは本文の先頭）
  start: async () => {},
  // 本文にカーソルを入れた所: 見出し「手順」の行を押す（カーソルのある行だけ、元の文字に戻る）
  cursor: async (app) => {
    const s = await app.state();
    const at = s.doc.text.indexOf('## 手順');
    if (at < 0) throw new Error('本文に「## 手順」が無い');
    const p = await app.point(at + 4);
    if (!p) throw new Error('見出しの行を描いていない');
    await app.clickAt(p.x, p.y + p.h / 2);
    await app.waitFor((t) => t.focus === 'editor', { message: '本文にフォーカスが入る' });
  },
  // 情報パネルを開いた所
  panel: async (app) => {
    await app.click('#tb-info');
  },
  // 探す窓（Ctrl+P）に字を打った所
  find: async (app) => {
    await app.key('Ctrl+P');
    await app.waitFor((s) => s.focus === 'quick', { message: 'Ctrl+P の欄が開く' });
    await app.type('手順');
    await app.waitFor((s) => s.quick === '手順', { message: 'Ctrl+P の欄に「手順」が入る' });
  },
  // 図のあるメモ: 一覧の行を押して開く。図（Mermaid）と数式を描くのを待つ
  diagram: async (app) => {
    await app.click(`row:memo:${DIAGRAM_MEMO}`);
    await app.waitFor((s) => s.doc?.file === DIAGRAM_MEMO, { message: '図のあるメモが開く' });
    await settle(app, 3000);
  },
  // タグで絞った所: タグの欄を開いて「infra」の行を押す
  tag: async (app) => {
    await app.click('#tag-head');
    await settle(app);
    await app.click(await findByText(app, 'tag-', 'infra'));
    await app.waitFor((s) => s.search === 'tag:infra', { message: '検索の欄が tag:infra になる' });
  },
  // 設定の画面: サイドバーの頭の歯車を押す
  settings: async (app) => {
    await app.click('#rail-settings');
    await app.waitFor((s) => !!s.settings, { message: '設定の画面が開く' });
  },
  // 変数付きコピーの窓: コードブロックのコピーのボタンを押す
  vars: async (app) => {
    const copy = (await app.elements('code-copy-')).find((e) => e.visible);
    if (!copy) throw new Error('コードブロックのコピーのボタンが無い');
    await app.click('#' + copy.path);
    await app.target('#vars-dialog');
  },
};

// Rust 版のテーマの名前（設定の theme）。動く画面の jadeDemo.setTheme も同じ名前を受ける
export const THEMES = ['stone-dark', 'stone-light'];

// theme のアプリを、初めの画面で起動する。初めの画面は、ホームページの絵（site/shots-src/take.mjs。どの絵も、起動して
//   Ctrl+P で「DB のバックアップ」を開き直してから 1 手動かす）と同じく、同じメモを Ctrl+P で開き直した所。起動したままでは、
//   フォーカスは検索欄にある（前は起動したままの所を初めの画面にしていて、ホームページの絵（本文にフォーカス）と動く画面の
//   フォーカスが違っても止まらなかった。2026-12-08）
export async function launchAt(theme) {
  const app = await App.launch({
    fixture: VAULT,
    rootName: 'Vault',
    // 情報パネルは閉じて始める（動く画面の初めと同じ）。呼び出しのキーは使わない（ほかの Jade とぶつかって知らせが出ないように）
    //   タブを戻したうえで、最近開いたメモの先頭を開く（app/loading.rs）ので、recent にも入れる
    uiState: { tabs: [FIRST_MEMO], recent: [FIRST_MEMO], rightTabs: [], showPanel: false },
    // 明暗は Windows の設定に合わせず、撮るテーマの方に決める
    prefs: { appearance: theme === 'stone-light' ? 'light' : 'dark', windowGlass: false, hotkey: '', captureHotkey: '' },
  });
  try {
    await app.waitFor((s) => s.doc?.file === FIRST_MEMO, { message: '初めのメモが開く' });
    const [w, h] = (await app.state()).viewport;
    if (w !== VIEW[0] || h !== VIEW[1]) await app.resize(...VIEW);
    await settle(app, 500);
    await app.quickOpen('DB のバックアップ', FIRST_MEMO);
    await app.waitFor((s) => s.focus === 'editor', { message: 'Ctrl+P で開いた後、本文にフォーカスが入る' });
    await settle(app, 500);
    return app;
  } catch (e) {
    await app.kill();
    throw e;
  }
}

export { settle };
