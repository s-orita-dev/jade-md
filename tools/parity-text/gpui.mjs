// jade-gpui（release 版）を隠したウィンドウで起動し、場面ごとに、描いた字と、字を隠す四角を JSON に書く
//   （字の突き合わせの道具。README.md）。起動と操作は E2E の道具（tools/e2e/lib.mjs）。設定は一時フォルダ。
// 使い方: node gpui.mjs <out.json>
import { readFileSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { App } from '../e2e/lib.mjs';

const HERE = dirname(fileURLToPath(import.meta.url));
const { stampTimes, W, H, SCALE, PAGES } = createRequire(import.meta.url)('./common.cjs');
const [out] = process.argv.slice(2);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const steps = JSON.parse(readFileSync(join(HERE, 'scenes.json'), 'utf8')).steps;

const app = await App.launch({
  fixture: join(HERE, '..', 'visual', 'vault'),
  prefs: { appearance: 'light', windowGlass: false, hotkey: '' },
  // Electron 版の初めの状態（情報パネルは閉じている）にそろえる
  //   ステータスとタグも、Electron 版と同じく開いておく（jade-rs は畳んだ形から始まる）
  uiState: { showPanel: false, sideStatusOpen: true, sideTagsOpen: true },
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
      const frame = async () => {
        const p = await app.painted({ x: 0, y: 0, w: W, h: H });
        return { glyphs: p.glyphs, quads: p.quads };
      };
      const frames = [await frame()];
      // 設定の箱とパレットの一覧は高さに上限があり、下の物は送らないと出ない。動かなくなるまで送りながら、全部を集めて、先頭へ戻す
      //   （設定は、ページを替えても送った位置が残る。Electron 版も同じ）
      const st = await app.state();
      const scroller = st.settings !== null ? '#set-body' : st.quick !== null ? '#quick-list' : null;
      if (scroller) {
        const to = async (d) => {
          await app.scroll(scroller, d);
          await app.hover(2, Math.floor(H / 2));
          await app.send('frame');
          return frame();
        };
        for (let n = 0; n < 40; n++) {
          const next = await to(300);
          if (JSON.stringify(next.glyphs) === JSON.stringify(frames.at(-1).glyphs)) break;
          frames.push(next);
        }
        await to(-20000);
      }
      scenes[s.shot] = { frames };
    }
  }
} finally {
  await app.close();
}
writeFileSync(out, JSON.stringify(scenes));
console.log(`gpui: ${Object.entries(scenes).map(([k, v]) => `${k}=${v.frames.length}`).join(' ')}`);
process.exit(0);
