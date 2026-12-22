// Rust 版の記録を取る: テーマ × 場面ごとに Rust 版を起動して場面を作り、描いた画面（PNG）と id の付いた部品の枠を書き出し、
// 突き合わせる部品（parts.mjs）の枠と地の色と、コードの行の字の色（parts.mjs の CODE_INK）と、フォーカスの場所・カーソルの位置を、記録（rust-record.json）にまとめる。look-check.mjs が、この記録と動く画面を突き合わせる。
//   窓を出さずに動かす（E2E の仕組み）ので、画面の鍵を取らない。release 版（target\release\jade-gpui.exe）が要る。
// 使い方: node site/demo/check/rust-record.mjs [--parts-only] [テーマ,…] [場面,…]
//   画像と部品の一覧は .audit/demo-rust-look/rust/<テーマ>/<場面>.png・.json に書く（並べた画像を作るのに使う）。
//   --parts-only は起動せずに、前に書いた画像と部品の一覧から記録だけを作り直す（突き合わせる部品を足したとき）。
//   記録は、取ったテーマ × 場面の所だけを書き換える
import { existsSync, mkdirSync, readFileSync, statSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';
import { CODE_INK, PARTS, SCENE_PARTS, dominantColor, inkProfile, rustRect } from './parts.mjs';
import { REPO, SCENES, THEMES, VIEW, launchAt, settle } from './rust-scenes.mjs';

const { encodeRgbaPng } = await import(pathToFileURL(join(REPO, 'tools', 'bench-image-lib.mjs')).href);
const { readPng } = await import(pathToFileURL(join(REPO, 'tools', 'e2e', 'ink.mjs')).href);

const args = process.argv.slice(2);
const partsOnly = args[0] === '--parts-only';
if (partsOnly) args.shift();
const [themeArg, sceneArg] = args;
const themes = themeArg ? themeArg.split(',') : THEMES;
const scenes = sceneArg ? sceneArg.split(',') : Object.keys(SCENES);
for (const s of scenes) if (!SCENES[s]) throw new Error('知らない場面: ' + s);
const shots = join(REPO, '.audit', 'demo-rust-look', 'rust');
const recordFile = join(REPO, 'site', 'demo', 'check', 'rust-record.json');
const exe = join(REPO, 'target', 'release', 'jade-gpui.exe');

const record = existsSync(recordFile) ? JSON.parse(readFileSync(recordFile, 'utf8')) : { themes: {} };
record.view = VIEW;
// --parts-only は前に撮った画像から作り直すので、画像を撮った版（記録にある物）のままにする
if (!partsOnly || !record.exe) record.exe = `target/release/jade-gpui.exe（${statSync(exe).mtime.toISOString()} にできた物）`;

// 場面の部品を測る。Rust 版に無い部品は、記録の取り方か対応表の誤りなので止める
function measure(elements, img, scale, theme, scene) {
  const out = {};
  for (const part of SCENE_PARTS[scene]) {
    const rect = rustRect(elements, part);
    if (!rect) throw new Error(`${theme} ${scene}: Rust 版に部品 ${part}（${PARTS[part].rust}）が無い`);
    out[part] = { rect: rect.map((v) => Math.round(v * 100) / 100) };
    if (PARTS[part].color !== false) out[part].color = dominantColor(img, rect, scale);
  }
  return out;
}

let failed = 0;
for (const theme of themes) {
  mkdirSync(join(shots, theme), { recursive: true });
  for (const scene of scenes) {
    let app;
    try {
      let elements;
      let img;
      let scale;
      let focus;
      if (partsOnly) {
        ({ elements, scale, focus } = JSON.parse(readFileSync(join(shots, theme, `${scene}.json`), 'utf8')));
        if (!focus) throw new Error(`${theme} ${scene}: 前に書いた部品の一覧に、フォーカスの記録が無い（--parts-only を付けずに取り直す）`);
        img = readPng(join(shots, theme, `${scene}.png`));
      } else {
        app = await launchAt(theme);
        await SCENES[scene](app);
        await settle(app, 600);
        elements = await app.elements('');
        // フォーカスの場所（search・quick・editor・other）と、本文にあるときはカーソルの位置（x・上・高さ）
        const st = await app.state();
        const caret = st.focus === 'editor' && st.doc ? await app.point(st.doc.selection[1]) : null;
        focus = { name: st.focus, caret: caret && [caret.x, caret.y, caret.h].map((v) => Math.round(v * 100) / 100) };
        const p = await app.pixels({ x: 0, y: 0, w: VIEW[0], h: VIEW[1] });
        scale = p.scale;
        writeFileSync(join(shots, theme, `${scene}.png`), encodeRgbaPng(p.w, p.h, p.data));
        writeFileSync(join(shots, theme, `${scene}.json`), JSON.stringify({ theme, scene, view: VIEW, scale, focus, elements }, null, 1));
        img = { w: p.w, h: p.h, at: (x, y) => { const i = (y * p.w + x) * 4; return [p.data[i], p.data[i + 1], p.data[i + 2]]; } };
      }
      record.scale = scale;
      (record.themes[theme] ??= {})[scene] = measure(elements, img, scale, theme, scene);
      ((record.focus ??= {})[theme] ??= {})[scene] = focus;
      if (CODE_INK.scenes.includes(scene)) {
        const line = elements.find((e) => e.visible && e.id === CODE_INK.line);
        if (!line) throw new Error(`${theme} ${scene}: Rust 版にコードの行 ${CODE_INK.line} が無い`);
        const [x, y, w, h] = line.bounds;
        const [top, bottom] = CODE_INK.pad;
        ((record.codeInk ??= {})[theme] ??= {})[scene] = {
          ...inkProfile(img, [x + 2, y + top, w - 4, CODE_INK.rowH], scale),
          second: inkProfile(img, [x + 2, y + top + CODE_INK.rowH, w - 4, h - top - bottom - CODE_INK.rowH], scale).ink,
        };
      }
      console.log(`ok   ${theme} ${scene}  部品 ${SCENE_PARTS[scene].length}`);
    } catch (e) {
      failed++;
      console.log(`fail ${theme} ${scene}  ${e.message}`);
    } finally {
      await app?.kill();
    }
  }
}
writeFileSync(recordFile, JSON.stringify(record, null, 1) + '\n');
process.exit(failed ? 1 : 0);
