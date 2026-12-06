// jade-gpui（release 版）を隠したウィンドウで起動し、場面ごとに、描いた字・四角（地と枠の線）を JSON に書く
//   （字の突き合わせの道具。README.md）。起動と操作は E2E の道具（tools/e2e/lib.mjs）。設定は一時フォルダ。
// 使い方: node gpui.mjs <theme> <shape> <out.json>
import { readFileSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { App } from '../e2e/lib.mjs';

const HERE = dirname(fileURLToPath(import.meta.url));
const { stampTimes, W, H, SCALE, PAGES } = createRequire(import.meta.url)('./common.cjs');
const [theme, shape, out] = process.argv.slice(2);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const steps = JSON.parse(readFileSync(join(HERE, 'scenes.json'), 'utf8')).steps;

const app = await App.launch({
  fixture: join(HERE, '..', 'visual', 'vault'),
  prefs: { theme, shape, windowGlass: false, hotkey: '' },
  // Electron 版の初めの状態（情報パネルは閉じている）にそろえる
  uiState: { showPanel: false },
  beforeStart: (a) => stampTimes(a.vault),
  // 画面の拡大率によらず、決めた拡大率で描かせる（common.cjs の SCALE）
  env: { JADE_E2E_SCALE: String(SCALE) },
});
// 状態を待つ（scenes.json の until。待てなければ落とす: 場面を撮り損ねて、黙って通らないように）
const UNTIL = {
  quick: (s) => s.quick !== null,
  settings: (s) => s.settings !== null,
  closed: (s) => s.quick === null && s.settings === null && s.modal === null && !Object.keys(s.targets).some((k) => k.startsWith('menu:')),
  menu: (s) => Object.keys(s.targets).some((k) => k.startsWith('menu:')),
  notice: (s) => s.notice !== null,
  split: (s) => s.statusbar?.split === true,
  history: (s) => s.modal === 'history',
};
const until = async (name) => {
  if (name.startsWith('memo:')) {
    const title = name.slice(5);
    return app.waitFor((s) => s.doc?.title === title, { timeout: 10000, message: `「${title}」が開きません` });
  }
  const fn = UNTIL[name];
  if (!fn) throw new Error(`知らない until「${name}」`);
  await app.waitFor(fn, { timeout: 10000, message: `状態「${name}」になりません` });
};
const scenes = {};
try {
  await app.resize(W, H);
  for (const s of steps) {
    if (s.app && s.app !== 'gpui') continue;
    if (s.wait) await sleep(s.wait);
    else if (s.until) await until(s.until);
    else if (s.key) await app.key(s.key);
    else if (s.text) await app.type(s.text);
    else if (s.command) await app.command(s.command);
    else if (s.page) await app.click(`#set-page-${PAGES.indexOf(s.page)}`);
    else if (s.rclickMemo) {
      const memo = (await app.state()).memos.find((m) => m.title === s.rclickMemo);
      if (!memo) throw new Error(`メモ「${s.rclickMemo}」がありません`);
      await app.rightClick(`row:memo:${memo.file}`);
    } else if (s.setDoc != null) await app.setDoc(s.setDoc);
    else if (s.click) await app.click(s.click);
    else if (s.shot) {
      // マウスは、どの物にも乗らない所へ（Electron 版の書き出しと同じ所）
      await app.hover(2, Math.floor(H / 2));
      await app.send('frame');
      const p = await app.painted({ x: 0, y: 0, w: W, h: H });
      // 字に役（タブ・場所の行）を付ける（compare.mjs の matchText が、同じ字が 2 か所に出る所で役の字で当てる）
      const roles = (await app.elements(''))
        .filter((e) => e.visible)
        .map((e) => ({ role: /^tab-[lr]-\d+$/.test(e.id) ? 'tab' : /^path-row(-2)?$/.test(e.id) ? 'path' : null, r: e.visible }))
        .filter((e) => e.role);
      const roleOf = (g) => {
        const [x, y] = [g.bounds[0] + g.bounds[2] / 2, g.bounds[1] + g.bounds[3] / 2];
        return roles.find(({ r }) => x >= r[0] && x < r[0] + r[2] && y >= r[1] && y < r[1] + r[3])?.role;
      };
      const glyphs = p.glyphs.map((g) => {
        const role = roleOf(g);
        return role ? { ...g, role } : g;
      });
      // 撮った拡大率も残す（決め打ちが効かずに撮った回を、比べる前に落とす。compare.mjs の scaleProblems）
      scenes[s.shot] = { glyphs, quads: p.quads, scale: (await app.state()).scale };
    }
  }
} finally {
  await app.close();
}
writeFileSync(out, JSON.stringify(scenes));
console.log(`gpui ${theme}/${shape}: ${Object.entries(scenes).map(([k, v]) => `${k}=${v.glyphs.length}`).join(' ')}`);
process.exit(0);
