// tools/theme-overrides.mjs（Electron 版のテーマの値を、jade-rs でわざと違える上書き）のテスト
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { existsSync, readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { parseBlocks } from './theme-css.mjs';
import { JADE_RS_VARS, OVERRIDE_COLUMNS, overridesTsv, parseOverridesTsv, readOverrides } from './theme-overrides.mjs';

// Electron 版の themes.css の代わり（土台のダーク・Light・すりガラスでだけ色を持つ Jade）
const ELECTRON = parseBlocks(`
:root { --line-soft: color-mix(in srgb, var(--line) 55%, transparent); }
:root, :root[data-theme="dark"] { --bg: #1f2023; --line: #303238; --accent: #3fb58c; }
:root[data-theme="light"] { --bg: #ffffff; --line: #dfe2e6; --accent: #23876a; }
:root[data-theme="light"][data-glass] { --bg: rgba(255, 255, 255, .82); }
:root[data-theme="jade"] { --bg: rgba(236, 253, 245, .56); }
:root[data-theme="jade"]:not([data-glass]) { --bg: #eff9f4; }
`);
const THEMES = ['dark', 'light', 'jade'];
const read = (css) => readOverrides(css, ELECTRON, THEMES);

test('理由の付いた上書きは、効くすりガラスの状態ごとに 1 行になる', () => {
  const r = read(':root[data-theme="light"] {\n  --line: #d9d7d2; /* jade-rs: 紙の地に合わせる */\n}\n');
  assert.deepEqual(r.errors, []);
  assert.deepEqual(r.rows, [
    { theme: 'light', glass: 'オフ', name: 'line', electron: '#dfe2e6', jadeRs: '#d9d7d2', reason: '紙の地に合わせる' },
    { theme: 'light', glass: 'オン', name: 'line', electron: '#dfe2e6', jadeRs: '#d9d7d2', reason: '紙の地に合わせる' },
  ]);
});

test('すりガラスのオフの層だけを上書きすれば、オフの行だけになる', () => {
  const r = read(':root[data-theme="jade"]:not([data-glass]) {\n  --bg: #f4f8f6; /* jade-rs: ミントを抜く */\n}\n');
  assert.deepEqual(r.errors, []);
  assert.deepEqual(r.rows.map((x) => [x.theme, x.glass, x.electron, x.jadeRs]), [['jade', 'オフ', '#eff9f4', '#f4f8f6']]);
});

test('半透明の値は @ の後ろに不透明度を書く（字の突き合わせの道具と同じ書き方）', () => {
  const r = read(':root[data-theme="jade"] {\n  --bg: rgba(236, 253, 245, .74); /* jade-rs: 黒い壁紙で灰に沈ませない */\n}\n');
  assert.deepEqual(r.errors, []);
  assert.deepEqual(r.rows.map((x) => [x.glass, x.electron, x.jadeRs]), [['オン', '#ecfdf5@0.56', '#ecfdf5@0.74']]);
});

test('理由の無い上書きは止める', () => {
  const r = read(':root[data-theme="light"] {\n  --line: #d9d7d2;\n}\n');
  assert.match(r.errors.join('\n'), /理由/);
});

test('理由が空白だけの上書きは止める', () => {
  for (const blank of ['/* jade-rs: */', '/* jade-rs:   */']) {
    const r = read(`:root[data-theme="light"] {\n  --line: #d9d7d2; ${blank}\n}\n`);
    assert.match(r.errors.join('\n'), /理由/, blank);
  }
});

test('Electron 版と同じ値の上書きは止める（もう要らない上書きを残さない）', () => {
  const r = read(':root[data-theme="light"] {\n  --line: #dfe2e6; /* jade-rs: 同じ */\n}\n');
  assert.match(r.errors.join('\n'), /効いていません/);
});

test('どの状態でも後ろの層に隠れて効かない上書きは止める', () => {
  // Jade の --bg は、オフは :not([data-glass]) の層、オンもテーマの層の半透明。テーマの層をオンと同じ値にすると、何も変わらない
  const r = read(':root[data-theme="jade"] {\n  --bg: rgba(236, 253, 245, .56); /* jade-rs: 効かない */\n}\n');
  assert.match(r.errors.join('\n'), /効いていません/);
});

test('Electron 版に無い変数は止める', () => {
  const r = read(':root[data-theme="light"] {\n  --paper-50: #f3f1ec; /* jade-rs: 足す */\n}\n');
  assert.match(r.errors.join('\n'), /Electron 版に無い変数/);
});

test('Electron 版に無いテーマ・決まった形でないセレクタは止める', () => {
  assert.match(read(':root[data-theme="indigo"] {\n  --bg: #fff; /* jade-rs: x */\n}\n').errors.join('\n'), /Electron 版に無いテーマ/);
  assert.match(read(':root[data-theme="light"] .tab {\n  --bg: #fff; /* jade-rs: x */\n}\n').errors.join('\n'), /セレクタ/);
});

test('上書きの表（docs/theme-overrides.tsv）は、書き出して読み戻すと同じになる', () => {
  const r = read(':root[data-theme="light"] {\n  --line: #d9d7d2; /* jade-rs: 紙の地に合わせる */\n}\n');
  const tsv = overridesTsv(r.rows);
  assert.equal(tsv.split('\n')[0], OVERRIDE_COLUMNS.join('\t'));
  assert.deepEqual(parseOverridesTsv(tsv), r.rows);
});

test('上書きが無ければ、表は見出しだけ', () => {
  const r = read('/* まだ無い */\n');
  assert.deepEqual(r.errors, []);
  assert.equal(overridesTsv(r.rows), OVERRIDE_COLUMNS.join('\t') + '\n');
});

// ---------- jade-rs だけの変数（JADE_RS_VARS。R173 の --accent-text） ----------

test('jade-rs だけの変数は、Electron 版で代わりに当たる変数の色と並べて 1 行になる', () => {
  const r = read(':root[data-theme="dark"] {\n  --accent-text: #57cca0; /* jade-rs: 字を 4.5 に */\n}\n');
  assert.deepEqual(r.errors, []);
  assert.deepEqual(r.rows.map((x) => [x.theme, x.glass, x.name, x.electron, x.jadeRs]), [
    ['dark', 'オフ', 'accent-text', '#3fb58c', '#57cca0'],
    ['dark', 'オン', 'accent-text', '#3fb58c', '#57cca0'],
  ]);
  // 一覧に無い Electron 版に無い変数は、前のとおり止める
  assert.match(read(':root[data-theme="dark"] {\n  --accent-txt: #57cca0; /* jade-rs: x */\n}\n').errors.join('\n'), /Electron 版に無い変数/);
});

// 本物の Electron 版の themes.css で照らす（無い PC では飛ばす）。一覧のキーが Electron 版に入ったら、jade-rs だけの変数ではなくなる
const JADE_DIR = process.env.JADE_DIR ?? 'C:\\projects\\Jade';
const themesCss = join(JADE_DIR, 'renderer', 'themes.css');
test('JADE_RS_VARS のキーは Electron 版の themes.css に無く、代わりの変数はある', { skip: !existsSync(themesCss) && `${themesCss} が無い` }, () => {
  const css = readFileSync(themesCss, 'utf8');
  const declared = (name) => new RegExp(`--${name}\\s*:`).test(css);
  for (const [name, electron] of Object.entries(JADE_RS_VARS)) {
    assert.equal(declared(name), false, `--${name} は Electron 版の themes.css にある（jade-rs だけの変数ではない）`);
    assert.equal(declared(electron), true, `代わりの --${electron} が Electron 版の themes.css に無い`);
  }
});

// overrides.css に書いていないテーマ（Light・Dark のほか）は、gen-themes.mjs が代わりの変数の値を入れる（themes_gen.rs で見る）
test('overrides.css に書いていないテーマは、jade-rs だけの変数に代わりの変数の値が入る', () => {
  const here = dirname(fileURLToPath(import.meta.url));
  const src = readFileSync(join(here, '..', 'apps', 'jade-gpui', 'src', 'themes_gen.rs'), 'utf8');
  const overrides = readFileSync(join(here, '..', 'apps', 'jade-gpui', 'themes', 'overrides.css'), 'utf8');
  const start = src.indexOf('pub const THEMES:');
  const table = src.slice(start, src.indexOf('\n];', start));
  const themes = table.split(/\n    Theme \{/).slice(1);
  assert.ok(themes.length > 2, 'themes_gen.rs の THEMES が読めない');
  let seen = 0;
  for (const t of themes) {
    const key = /key: "([^"]+)"/.exec(t)[1];
    for (const [name, electron] of Object.entries(JADE_RS_VARS)) {
      if (new RegExp(`data-theme="${key}"[^{]*\\{[^}]*--${name}\\s*:`).test(overrides)) continue;
      const field = (f) => new RegExp(`\\b${f}: (0x[0-9a-f]{8})`).exec(t)?.[1];
      assert.equal(field(name.replace(/-/g, '_')), field(electron.replace(/-/g, '_')), `${key}: --${name} に --${electron} の値が入っていない`);
      seen++;
    }
  }
  assert.ok(seen > 0, 'overrides.css に書いていないテーマが無い');
});
