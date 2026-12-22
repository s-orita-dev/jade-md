// 動く画面（demo/app）の見た目を、Rust 版の記録（rust-record.json。rust-record.mjs が作る）と突き合わせる。
//   テーマ × 場面ごとに、頭の無い Edge で動く画面を Rust 版と同じ大きさ（1280×800、倍率 1.25）で開き、window.jadeDemo で場面を作り、
//   部品（parts.mjs）の枠と地の色を測って比べる。許す差は parts.mjs の TOL_PX・TOL_RGB。1 つでも合わなければ終了コード 1。
//   あわせて、字を打つ欄のほかにフォーカスの印が無いことと、上の段とサイドバーの境目の帯が 1 色であること（parts.mjs の SEAMS）と、
//   コードの行の字の色が Rust 版と同じであること（parts.mjs の CODE_INK）と、フォーカスの場所とカーソルの位置が Rust 版と同じで
//   あること（parts.mjs の focusMismatch）と、設定の画面で、消えた物（前のテーマ・形。parts.mjs の NOT_OFFERED）が
//   出ていないことを見る。初めの画面（start）は、倍率 1 でも回す（parts.mjs の OTHER_DPR）。
//   撮った画像は .audit/demo-rust-look/demo/<テーマ>/<場面>.png（倍率 1 は <場面>@1x.png）に書く（Rust 版の画像と並べて目で見るため）。
// 使い方: node site/demo/check/look-check.mjs [--base http://localhost:4173] [--no-look] [テーマ,…] [場面,…]
//   既定では、動く画面の一覧（../build.mjs の demoEntries）を自分で配る（127.0.0.1 の空いている番号）。--base で、動いているサーバーを使う。
//   --no-look は、見た目の層（look.css・look.js）を空にして配る（合わせる前の画面で、この道具が落ちることを確かめるため）
//   --unfocused は、画面の窓が前に無いとき（ホームページで枠の外を押した後、アプリの画面の中の枠）と同じく、document.hasFocus() を
//   false にして場面を作る。CodeMirror は、そのとき「フォーカスあり」の印（.cm-focused）を付けない（2026-12-08、本文にカーソルの
//   操作が、この印を待って落ちた）
import http from 'node:http';
import { mkdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';
import { demoEntries, rustThemes } from '../build.mjs';
import { CODE_INK, OTHER_DPR, PARTS, SCENE_PARTS, SEAMS, SEAM_SCENES, TOL_PX, TOL_RGB, codeRunsExpression, compare, demoRectsExpression, dominantColor, focusExpression, focusMismatch, inkColumns, inkMismatch, inkProfile, offeredExpression, offeredMismatch, rgbOf, seamOff } from './parts.mjs';

const REPO = join(import.meta.dirname, '..', '..', '..');
// スクロールバーを隠さずに撮る（ふつうのブラウザーと同じく、スクロールできる欄はバーの分だけ中身が狭い。Rust 版も同じ。
//   apps/jade-gpui/src/scrollbar.rs の BAR_W）
process.env.CDP_SCROLLBARS = '1';
const { launch } = await import(pathToFileURL(join(REPO, 'site', 'design', 'tools', 'cdp.mjs')).href);
const { readPng } = await import(pathToFileURL(join(REPO, 'tools', 'e2e', 'ink.mjs')).href);
const record = JSON.parse(readFileSync(join(import.meta.dirname, 'rust-record.json'), 'utf8'));

const args = process.argv.slice(2);
const flag = (name) => {
  const i = args.indexOf(name);
  return i < 0 ? false : args.splice(i, 1).length > 0;
};
const option = (name) => {
  const i = args.indexOf(name);
  return i < 0 ? null : args.splice(i, 2)[1];
};
const noLook = flag('--no-look');
const unfocused = flag('--unfocused');
let base = option('--base');
const [themeArg, sceneArg] = args;
const themes = themeArg ? themeArg.split(',') : Object.keys(record.themes);
const scenes = sceneArg ? sceneArg.split(',') : Object.keys(SCENE_PARTS);
const shots = join(REPO, '.audit', 'demo-rust-look', noLook ? 'demo-before' : 'demo');
const [W, H] = record.view;

// 動く画面を自分で配る（/demo/… だけ）
let server = null;
if (!base) {
  const entries = demoEntries();
  const TYPES = { '.html': 'text/html', '.js': 'text/javascript', '.css': 'text/css', '.json': 'application/json', '.svg': 'image/svg+xml', '.md': 'text/markdown', '.txt': 'text/plain' };
  server = http.createServer((req, res) => {
    const rel = decodeURIComponent(req.url.split('?')[0]).replace(/^\/demo\//, '');
    const get = entries.get(rel);
    if (!get) return res.writeHead(404).end();
    const empty = noLook && (rel === 'look.css' || rel === 'look.js');
    res.writeHead(200, { 'content-type': (TYPES[rel.slice(rel.lastIndexOf('.'))] || 'application/octet-stream') + '; charset=utf-8', 'cache-control': 'no-store' });
    res.end(empty ? '' : get());
  });
  await new Promise((r) => server.listen(0, '127.0.0.1', r));
  base = `http://127.0.0.1:${server.address().port}`;
}

let failed = 0;
let total = 0;
const knownSeen = new Set(); // 既知の差のまま合った部品（最後に出す。合わせきれていないことを隠さないため）
// 場面と倍率の組。どの場面も Rust 版と同じ倍率で、OTHER_DPR の場面は、見る人の多い倍率でも回す
const sceneJobs = scenes.flatMap((scene) => [record.scale, ...(OTHER_DPR.scenes.includes(scene) ? [OTHER_DPR.dpr] : [])].map((dpr) => [scene, dpr]));
const browser = await launch();
try {
  for (const theme of themes) {
    for (const [scene, dpr] of sceneJobs) {
      const want = record.themes[theme]?.[scene];
      if (!want) throw new Error(`記録に ${theme} ${scene} が無い（rust-record.mjs で取る）`);
      const other = dpr !== record.scale;
      const label = `${theme} ${scene}${other ? `（倍率 ${dpr}）` : ''}`;
      const page = await browser.page();
      try {
        await page.size(W, H, { dpr });
        await page.goto(`${base}/demo/app/index.html?theme=${theme}`, { wait: 200 });
        // 場面を作る。窓口が無い画面（作る前の画面）では、初めの画面だけを見る
        const made = await page.eval(`(async () => {
          if (!window.jadeDemo) return 'jadeDemo が無い';
          await jadeDemo.ready;
          if (${unfocused}) document.hasFocus = () => false;
          if (${JSON.stringify(scene)} !== 'start') await jadeDemo.run(${JSON.stringify(scene)});
          return 'ok';
        })()`);
        if (made !== 'ok') throw new Error(made);
        const rects = await page.eval(demoRectsExpression(SCENE_PARTS[scene]));
        const focusHave = await page.eval(focusExpression);
        const file = join(shots, theme, `${scene}${other ? `@${dpr}x` : ''}.png`);
        mkdirSync(join(shots, theme), { recursive: true });
        await page.shot(file);
        const img = readPng(file);
        const bad = [];
        for (const part of SCENE_PARTS[scene]) {
          total++;
          const colorOn = PARTS[part].color !== false;
          const demo = { rect: rects[part], color: rects[part] && colorOn ? dominantColor(img, rects[part], dpr) : null };
          const { known } = PARTS[part];
          const why = compare(want[part], demo, colorOn, known);
          if (why) bad.push(`  ${part.padEnd(12)} ${why}${known ? '（既知の差を引いた後）' : ''}`);
          else if (known) knownSeen.add(`${part}: ${known.why}`);
        }
        // フォーカスの印（:focus-visible）。場面は、外のページのボタン（マウス）で作るので、Rust 版でマウスで開いたときと同じく、印は
        //   出ない（Rust 版は、キーで開いたときだけ出す。apps/jade-gpui/src/app/settings.rs 203 行）。字を打つ欄（input・textarea・本文）は、
        //   Chromium がどう入っても印の形にするので除く（2026-12-08、設定の画面の「閉じる」に、操作で開いたときだけ枠が出ていた）
        total++;
        const ring = await page.eval(`[...document.querySelectorAll(':focus-visible')]
          .filter((e) => !e.matches('textarea, [contenteditable="true"]') && !(e.tagName === 'INPUT' && /^(text|search|number|email|url|tel|password)$/.test(e.type)))
          .map((e) => (e.id ? '#' + e.id : e.tagName.toLowerCase())).join('、')`);
        if (ring) bad.push(`  フォーカスの印 ${ring} に :focus-visible が付いている（Rust 版は、マウスで開いた画面には出さない）`);
        // フォーカスの場所と、本文にあるときのカーソルの位置（parts.mjs の focusMismatch）
        total++;
        const focusWant = record.focus?.[theme]?.[scene];
        if (!focusWant) throw new Error(`記録に ${theme} ${scene} のフォーカスが無い（rust-record.mjs で取る）`);
        const focusOff = focusMismatch(focusWant, focusHave);
        if (focusOff) bad.push(`  フォーカス   ${focusOff}`);
        // 境目の帯（上の段とサイドバーの「ボーダーレス」。parts.mjs の SEAMS）
        const seams = SEAM_SCENES.includes(scene) ? Object.entries(SEAMS) : [];
        for (const [name, rect] of seams) {
          total++;
          const off = seamOff(img, rect, dpr);
          if (off) bad.push(`  ${name.padEnd(12)} 境目の帯に、線か色の違う所がある（${off.count} 画素。最初は ${off.at}）`);
        }
        // コードの字の色（parts.mjs の CODE_INK）: 動く画面の、同じ色の固まりごとに、芯の色を Rust 版の同じ列と比べる
        let runs = [];
        if (CODE_INK.scenes.includes(scene)) {
          const inkWant = record.codeInk?.[theme]?.[scene];
          if (!inkWant) throw new Error(`記録に ${theme} ${scene} のコードの字の色が無い（rust-record.mjs --parts-only で取り直す）`);
          runs = await page.eval(codeRunsExpression);
          total++;
          if (!runs.length) {
            bad.push('  code-ink     動く画面のコードの行に、字の固まりが無い');
          } else {
            // 動く画面の字の帯は、固まりの枠をすべて囲む枠
            const x = Math.min(...runs.map((r) => r.rect[0]));
            const y = Math.min(...runs.map((r) => r.rect[1]));
            const band = [x, y, Math.max(...runs.map((r) => r.rect[0] + r.rect[2])) - x, Math.max(...runs.map((r) => r.rect[1] + r.rect[3])) - y];
            const row1 = [band[0], band[1], band[2], Math.min(band[3], CODE_INK.rowH - 2)];
            const inkHave = inkProfile(img, row1, dpr);
            const near = (a, b) => a.every((v, i) => Math.abs(v - b[i]) <= CODE_INK.tol);
            const off = runs.flatMap(({ text, rect }) => {
              if (rect[1] > y + CODE_INK.rowH / 2) {
                const p = inkProfile(img, rect, dpr);
                const far = (c) => c.reduce((s, v, i) => s + Math.abs(v - rgbOf(p.bg)[i]), 0);
                const core = inkColumns(p, rect[0], rect[2], dpr).sort((a, b) => far(b) - far(a))[0];
                const second = inkWant.second.split(',').filter(Boolean).map(rgbOf);
                return core && !second.some((c) => near(core, c)) ? [`「${text}」 2 段目の色 ${core} が Rust 版の 2 段目に無い`] : [];
              }
              const cols = (profile, scale) => inkColumns(profile, rect[0], rect[2], scale);
              const why = inkMismatch(cols(inkWant, record.scale), rgbOf(inkWant.bg), cols(inkHave, dpr), rgbOf(inkHave.bg), CODE_INK.tol);
              return why ? [`「${text}」 ${why}`] : [];
            });
            if (off.length) bad.push(`  code-ink     コードの字の色が ${off.length} か所違う: ${off.join('、')}`);
          }
        }
        // 消えた物（parts.mjs の NOT_OFFERED）。jadeDemo.setTheme を試すので、撮って測った後に見る
        const offerCheck = scene === 'settings';
        if (offerCheck) {
          total++;
          const off = offeredMismatch(rustThemes().map((t) => t.key), await page.eval(offeredExpression));
          if (off) bad.push(`  選べる物     ${off}`);
        }
        failed += bad.length;
        // 落ちたときは、ページが描いていたか（隠れたページは描き直しが止まり、動きの途中のまま測ることがある）も出す
        const seen = bad.length
          ? `（ページ: ${await page.eval("`${document.visibilityState}・フォーカス ${document.hasFocus()}・動きの途中 ${document.getAnimations().filter((a) => a.playState === 'running' && Number.isFinite(a.effect?.getComputedTiming().endTime)).length}`")}）`
          : '';
        console.log(`${bad.length ? 'fail' : 'ok  '} ${label}  部品 ${SCENE_PARTS[scene].length}・フォーカスの印と場所${seams.length ? `・境目 ${seams.length}` : ''}${runs.length ? `・コードの字の色（固まり ${runs.length}）` : ''}${offerCheck ? '・選べる物' : ''}${bad.length ? ` のうち ${bad.length} が合わない${seen}` : ''}`);
        for (const line of bad) console.log(line);
      } catch (e) {
        failed++;
        console.log(`fail ${label}  ${e.message}`);
      } finally {
        await page.close();
      }
    }
  }
} finally {
  await browser.close();
  server?.close();
}
if (knownSeen.size) console.log(`\n既知の差（parts.mjs の known。差が変わると落ちる）:\n${[...knownSeen].map((k) => '  ' + k).join('\n')}`);
console.log(`\n部品・フォーカスの印と場所・境目・コードの字の色・選べる物 ${total} のうち ${failed} が合わない（位置と大きさは ±${TOL_PX}px、色は成分ごとに ±${TOL_RGB}、コードの字の芯の色は ±${CODE_INK.tol}）。画像: ${shots}`);
process.exit(failed ? 1 : 0);
