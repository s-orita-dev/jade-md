// Electron 版 Jade のテーマの色と形を、jade-gpui の Rust の表にする道具。
//   色: apps/jade-gpui/src/themes_gen.rs（形のための色も、テーマごとに計算して入れる）。
//       すりガラスがオフの THEMES と、オンの GLASS_THEMES の 2 組（themes.css の data-glass の有無）
//   形: apps/jade-gpui/src/shapes_gen.rs（窓枠・ブロック・帳面の宣言と、部品の寸法）
//   絵: apps/jade-gpui/src/icons_gen.rs と apps/jade-gpui/assets/icons/<名前>.svg（icons.js の PATHS の全部と、JADE_RS_ICONS の jade-rs だけのもの）
//
//   node tools/gen-themes.mjs [Jade のフォルダ]          表を書き出す
//   node tools/gen-themes.mjs --check [Jade のフォルダ]  書かずに、今の表と照らし合わせる（違えば終了コード 1）
//
// Jade のフォルダは、引数 → 環境変数 JADE_DIR → C:\projects\Jade の順で決める。
// 出典（読むだけ。書き換えない）: renderer/themes.css・shapes.css・style.css・themelist.js・mdcolors.js・icons.js。
// 色は手で写さない。必要な変数が 1 つでも無いテーマがあれば、テーマ名と変数名を出して終了コード 1 で止まる
// （黙って既定値にしない）。

import { existsSync, mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { spawnSync } from 'node:child_process';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { DROPPED_THEMES, channels, evalColor, fromChannels, hex, parseBlocks, parseColor, resolveColor, splitTop, themeVars } from './theme-css.mjs';
import { JADE_RS_VARS, overridesTsv, readOverrides } from './theme-overrides.mjs';

const args = process.argv.slice(2);
const check = args.includes('--check');
const jadeDir = args.find((a) => !a.startsWith('--')) ?? process.env.JADE_DIR ?? 'C:\\projects\\Jade';
const srcDir = path.join(path.dirname(fileURLToPath(import.meta.url)), '..', 'apps', 'jade-gpui', 'src');
const outPath = path.join(srcDir, 'themes_gen.rs');
const shapesOutPath = path.join(srcDir, 'shapes_gen.rs');
const iconsOutPath = path.join(srcDir, 'icons_gen.rs');
const iconsDir = path.join(srcDir, '..', 'assets', 'icons');
// jade-rs で Electron 版の値を違えた所の一覧（overrides.css から作る。--check も照らす）
const overridesTsvPath = path.join(srcDir, '..', '..', '..', 'docs', 'theme-overrides.tsv');

const errors = [];
const fail = (msg) => errors.push(msg);
const readSource = (name) => {
  const p = path.join(jadeDir, 'renderer', name);
  if (!existsSync(p)) {
    fail(`${p} が読めません`);
    return '';
  }
  return readFileSync(p, 'utf8');
};

// 色の読み取り・themes.css の分け方・変数の解決は tools/theme-css.mjs

// ---------- 書式の色の既定（style.css の規則） ----------

// strong: style.css の `.tok-strong { color: var(--md-strong, color-mix(in srgb, currentColor 55%, var(--text-strong))) }`
//   currentColor は本文の色（--text）。チャンネルごとに text*0.55 + text_strong*0.45 を丸める
const mixStrong = (text, strong) => {
  const a = channels(text);
  const b = channels(strong);
  return fromChannels(a.map((v, i) => Math.round(v * 0.55 + b[i] * 0.45)));
};

// ---------- Rust の表に入れる項目 ----------

// [Rust のフィールド名, CSS の変数名]（Colors の並び）
const COLOR_FIELDS = [
  ['bg', 'bg'], ['panel', 'panel'], ['bar_bg', 'bar-bg'], ['text', 'text'], ['text_strong', 'text-strong'], ['sub', 'sub'],
  ['line', 'line'], ['hover', 'hover'], ['input_bg', 'input-bg'], ['accent', 'accent'], ['on_accent', 'on-accent'], ['accent_text', 'accent-text'], ['danger', 'danger'], ['danger_bg', 'danger-bg'], ['warn', 'warn'],
  ['side_bg', 'side-bg'], ['side_text', 'side-text'], ['side_sub', 'side-sub'], ['side_line', 'side-line'], ['side_hover', 'side-hover'],
  ['side_sel_bg', 'side-sel-bg'], ['side_sel_text', 'side-sel-text'], ['side_accent', 'side-accent'],
  ['selection', 'selection'], ['mark_bg', 'mark-bg'], ['mark_text', 'mark-text'], ['mark_cur_bg', 'mark-cur-bg'], ['mark_cur_text', 'mark-cur-text'],
  ['code_bg', 'code-bg'], ['code_inline_bg', 'code-inline-bg'], ['code_inline_text', 'code-inline-text'], ['code_inline_veil', 'code-inline-veil'],
  ['quote_line', 'quote-line'], ['list_guide', 'list-guide'], ['add_bg', 'add-bg'], ['del_bg', 'del-bg'],
  ['btn_bg', 'btn-bg'], ['rail_bg', 'rail-bg'], ['side_input', 'side-input'], ['line_soft', 'line-soft'], ['side_line_soft', 'side-line-soft'],
  ['backdrop', 'backdrop'], ['toast_bg', 'toast-bg'], ['toast_text', 'toast-text'],
  ['here', 'here'], ['shu', 'shu'], ['chip', 'chip'], ['amber', 'amber'],
  ['side_warn', '@side-warn'],
];
// サイドバーの一覧・ステータス欄の「保留」の印の色（themes.css 322 行。Jade だけ明るい黄）。規則が無いテーマは --warn
const SIDE_WARN_RULE = (key) => `:root[data-theme="${key}"] :is(:is(#list, #favpane) li.memo, .status-row) .st-on-hold .ico`;
// 帳面にしか無い色（朱・札の黄・琥珀）。無いテーマは、近い役目の色で埋める（帳面のほかでは使わない）
const FALLBACK_FIELDS = { shu: 'danger', chip: 'hover', amber: 'warn' };
// jade-rs だけの変数（tools/theme-overrides.mjs の JADE_RS_VARS）。書いていないテーマは、Electron 版で代わりに当たる変数の色
for (const [name, electron] of Object.entries(JADE_RS_VARS)) FALLBACK_FIELDS[name.replace(/-/g, '_')] = electron;
// コールアウトの種類（style.css の .cm-callout-<種類>。note は .cm-callout の既定）
const CALLOUT_KINDS = ['note', 'tip', 'important', 'warning', 'danger'];
const SYN_FIELDS = [
  ['keyword', 'syn-keyword'], ['string', 'syn-string'], ['comment', 'syn-comment'], ['number', 'syn-number'],
  ['func', 'syn-func'], ['ty', 'syn-type'], ['prop', 'syn-prop'], ['tag', 'syn-tag'],
];
const MD_FIELDS = ['mark', 'heading', 'strong', 'em', 'strike', 'code', 'link', 'quote', 'accent'];

// 1 テーマの色を作る（足りない変数は errors に積む）。glass はすりガラスがオンのときの色
function buildTheme(entry, blocks, shapeBlocks, styleBlocks, glass) {
  const key = entry.key;
  const base = blocks.get(':root, :root[data-theme="dark"]');
  const own = blocks.get(`:root[data-theme="${key}"]`);
  const noGlass = blocks.get(`:root[data-theme="${key}"]:not([data-glass])`);
  if (!base) {
    fail('themes.css に、土台のブロック（:root, :root[data-theme="dark"]）がありません');
    return null;
  }
  if (!own && key !== 'dark') {
    fail(`テーマ ${key}: themes.css に :root[data-theme="${key}"] のブロックがありません`);
    return null;
  }
  // すりガラスのオン・オフの上書きが、どちらも無ければ、すりガラスの色を決められない（重ね方は theme-css.mjs の themeVars）
  const withGlass = blocks.get(`:root[data-theme="${key}"][data-glass]`);
  if (glass && !noGlass && !withGlass) fail(`テーマ ${key}: themes.css に、すりガラスのオン・オフで色を変えるブロックがありません`);
  const vars = themeVars(blocks, key, glass);
  const get = (name) => {
    const c = resolveColor(vars, name);
    if (c === null) fail(`テーマ ${key}: --${name} が無い、または色として読めません（${vars[name] ?? '未定義'}）`);
    return c ?? 0;
  };
  // --side-accent は jade・jade-deep にしか無い。無ければ --accent
  const sideAccent = vars['side-accent'] === undefined ? get('accent') : get('side-accent');
  const c = {};
  for (const [field, name] of COLOR_FIELDS) {
    if (field === 'side_accent') c[field] = sideAccent;
    else if (field === 'side_warn') {
      const v = blocks.get(SIDE_WARN_RULE(key))?.['@color'];
      const w = v === undefined ? get('warn') : evalColor(vars, v, []);
      if (w === null) fail(`テーマ ${key}: サイドバーの保留の印の色が読めません（${v}）`);
      c[field] = w ?? 0;
    }
    else if (FALLBACK_FIELDS[field] && vars[name] === undefined) c[field] = get(FALLBACK_FIELDS[field]);
    else c[field] = get(name);
  }
  const syn = {};
  for (const [field, name] of SYN_FIELDS) syn[field] = get(name);
  const scheme = (name) => {
    const v = vars[name];
    if (v !== 'dark' && v !== 'light') fail(`テーマ ${key}: --${name} が dark・light のどちらでもありません（${v ?? '未定義'}）`);
    return v === 'dark';
  };
  // 文字の太さ（--weight-title など。数の値）
  const weight = (name) => {
    const v = Number(vars[name]);
    if (!Number.isInteger(v) || v < 100 || v > 900) fail(`テーマ ${key}: --${name} が文字の太さとして読めません（${vars[name] ?? '未定義'}）`);
    return v;
  };
  // 書式の色の既定（style.css の規則。--md-link・--md-quote・--md-accent は themes.css にある）
  const md = {
    mark: c.sub, // style.css 586・588 行: --md-mark-auto は --sub（常に見せる設定のときの薄さは実行時に重ねる）
    heading: vars['md-heading'] === undefined ? c.text : get('md-heading'), // style.css 565 行: .cm-h { color: var(--md-heading, currentColor) }
    strong: mixStrong(c.text, c.text_strong), // style.css 574 行: .tok-strong
    em: c.text, // style.css 576 行: .tok-em { color: var(--md-em, currentColor) }
    strike: c.sub, // style.css 577 行: .tok-strike { color: var(--md-strike, var(--sub)) }
    code: c.code_inline_text, // style.css 595 行: .cm-inline-code { color: var(--md-code, var(--code-inline-text)) }
    link: get('md-link'), // style.css 596 行: .cm-link { color: var(--md-link) }
    quote: get('md-quote'),
    accent: get('md-accent'),
  };
  return {
    key, name: entry.name, dark: scheme('scheme'), sideDark: scheme('side-scheme'), swatch: entry.swatch, c, syn, md,
    weightTitle: weight('weight-title'),
    co: buildCallouts(key, vars, blocks, styleBlocks),
    shadow: parseShadow(key, vars),
    sh: buildShapeColors(key, vars, shapeBlocks),
    // テーマが字体の並びの頭に足す字体（帳面の --font-ui: "BIZ UDPGothic", var(--font-gothic)）。引用符で囲んだ名前だけ
    fonts: [...String(own?.['font-ui'] ?? '').matchAll(/"([^"]+)"/g)].map((m) => m[1]),
  };
}

// コールアウトの種類の色（--co）。style.css の .cm-callout（note）と .cm-callout-<種類> に、
// themes.css のそのテーマの規則（:root[data-theme="<key>"] … .cm-line.cm-callout など）を、書いた順に重ねる
function buildCallouts(key, vars, themeBlocks, styleBlocks) {
  const body = ':is(.e-body, #help-body) .cm-line';
  const rules = [
    ...[...styleBlocks].filter(([sel]) => sel.startsWith(body + '.cm-callout')),
    ...[...themeBlocks].filter(([sel]) => sel.startsWith(`:root[data-theme="${key}"] ${body}`)),
  ];
  const co = {};
  for (const kind of CALLOUT_KINDS) {
    // 種類の付かない .cm-callout はすべての種類に効く。.cm-callout-<種類> はその種類だけ
    const hits = (sel) => new RegExp(`\\.cm-callout-${kind}\\b`).test(sel) || /\.cm-callout(?![-\w])/.test(sel);
    let value;
    for (const [sel, decl] of rules) if (decl.co !== undefined && hits(sel)) value = decl.co;
    const c = value === undefined ? null : evalColor(vars, value, []);
    if (c === null) fail(`テーマ ${key}: コールアウト ${kind} の --co が無い、または色として読めません（${value ?? '未定義'}）`);
    co[kind] = c ?? 0;
  }
  return co;
}

// --shadow（box-shadow の並び）を層にする。1 層は「x y ぼかし [広がり] 色」
function parseShadow(key, vars) {
  const raw = vars.shadow;
  const layers = (raw === undefined ? [] : splitTop(raw)).map((layer) => {
    const m = /^\s*(-?[\d.]+)(?:px)?\s+(-?[\d.]+)(?:px)?\s+([\d.]+)(?:px)?(?:\s+(-?[\d.]+)(?:px)?)?\s+(\S.*?)\s*$/.exec(layer);
    const color = m ? evalColor(vars, m[5], []) : null;
    return m && color !== null ? { x: +m[1], y: +m[2], blur: +m[3], spread: +(m[4] ?? 0), color } : null;
  });
  if (layers.length === 0 || layers.includes(null)) fail(`テーマ ${key}: --shadow が読めません（${raw ?? '未定義'}）`);
  return layers.filter(Boolean);
}

// ---------- 形のための色（shapes.css・themes.css の color-mix の式を、テーマごとに計算する） ----------

// [Rust のフィールド名, 重ねる shapes.css のブロック（後が勝つ。{key} はテーマ名）, CSS の変数名（@ で始まるものは規則の値）]
const SHAPE_COLOR_FIELDS = [
  ['accent_fill', [':root'], 'accent-fill'], // 強調色のベタ塗り（ブロックの選択中の行・タブ）
  ['side_fill', [':root', ':root[data-theme="{key}"]'], 'side-fill'], // サイドバーの中のベタ塗り（Jade だけ --side-accent）
  ['on_side_fill', [':root', ':root[data-theme="{key}"]'], 'on-side-fill'],
  ['fr_rest', [':root[data-shape="frame"]'], 'fr-rest'], // 窓枠: 操作していない枠の線
  ['side_fr_line', [':root[data-shape="frame"]', ':root[data-shape="frame"] #sidebar'], 'fr-line'], // 窓枠: サイドバーの枠の線
  ['blk', [':root[data-shape="block"]'], 'blk'], // ブロック: ボタン・札の面
  ['side_blk', [':root[data-shape="block"]'], 'side-blk'],
  ['tag', [':root[data-shape="block"]'], 'tag'], // ブロック: 斜めに切った札の地
  ['side_tag', [':root[data-shape="block"]'], 'side-tag'],
  ['tag_paper', [':root[data-shape="block"]'], 'tag-paper'],
  // ブロック: 分割表示のもう一方のペインの、選択中のタブの地（563 行）
  ['tab_off_fill', [':root[data-shape="block"]', ':root[data-shape="block"] body.split .pane:not(.active) .tab.on'], '@background'],
];

function buildShapeColors(key, themeVars, shapeBlocks) {
  const sh = {};
  for (const [field, sels, name] of SHAPE_COLOR_FIELDS) {
    const vars = { ...themeVars };
    for (const sel of sels) Object.assign(vars, shapeBlocks.get(sel.replace('{key}', key)) ?? {});
    const c = resolveColor(vars, name);
    if (c === null) fail(`テーマ ${key}: 形の色 ${name.startsWith('@') ? name.slice(1) : '--' + name} が無い、または色として読めません（${vars[name] ?? '未定義'}）`);
    sh[field] = c ?? 0;
  }
  return sh;
}

// ---------- themelist.js ----------

// themelist.js は package.json の type が commonjs の置き場にあるので、ファイルの URL では読めない。
// 依存が無いので、文字にして data: URL から読む
async function readThemeModule(text) {
  if (!text) return null;
  return import('data:text/javascript;base64,' + Buffer.from(text, 'utf8').toString('base64'));
}

function readThemeList(mod) {
  if (!mod) return [];
  const list = mod.THEMES;
  if (!Array.isArray(list) || list.length === 0) {
    fail('themelist.js の THEMES が読めません');
    return [];
  }
  return list.map((t) => {
    const swatch = [t.side, t.main, t.accent].map((v) => parseColor(String(v)));
    if (swatch.some((v) => v === null)) fail(`themelist.js: テーマ ${t.key} の見本の色（side・main・accent）が読めません`);
    return { key: t.key, name: t.name, swatch: swatch.map((v) => v ?? 0), shape: t.shape ?? null };
  });
}

// ---------- 形（themelist.js の SHAPES と、shapes.css・themes.css の形の変数） ----------

// '4px' を数にする。読めなければ null
const pxOf = (v) => {
  const m = /^\s*(-?[\d.]+)px\s*$/.exec(v ?? '');
  return m ? +m[1] : null;
};

// SHAPES の look（画面で測った値）を、GPUI の描画で使う形の宣言にする。
// 角丸は CSS の変数（窓枠・ブロックは shapes.css の :root[data-shape]、帳面は固定しているテーマの themes.css のブロック）から取り、
// look の radius と食い違えば止める
function buildShapes(mod, themes, shapeBlocks, themeBlocks) {
  if (!mod) return null;
  const { SHAPES, STANDARD_SHAPES, DEFAULT_SHAPE } = mod;
  if (!SHAPES || !Array.isArray(STANDARD_SHAPES) || typeof DEFAULT_SHAPE !== 'string') {
    fail('themelist.js の SHAPES・STANDARD_SHAPES・DEFAULT_SHAPE が読めません');
    return null;
  }
  const fixed = themes.filter((t) => t.shape).map((t) => [t.key, t.shape]);
  const defs = Object.entries(SHAPES).map(([key, s]) => {
    const look = s.look ?? {};
    const owner = fixed.find(([, shape]) => shape === key)?.[0];
    const vars = shapeBlocks.get(`:root[data-shape="${key}"]`) ?? (owner && themeBlocks.get(`:root[data-theme="${owner}"]`)) ?? {};
    const radius = pxOf(vars.radius);
    const radiusLg = pxOf(vars['radius-lg']);
    const radiusChip = pxOf(vars['radius-chip']);
    if (radius === null || radiusLg === null || radiusChip === null) fail(`形 ${key}: --radius・--radius-lg・--radius-chip が読めません`);
    if (radius !== null && pxOf(look.radius) !== radius) fail(`形 ${key}: CSS の --radius（${vars.radius}）と SHAPES の look.radius（${look.radius}）が違います`);
    const weight = String(look.sel ?? '').split(' ')[2];
    if (weight !== '400' && weight !== '700') fail(`形 ${key}: look.sel の文字の太さが読めません（${look.sel}）`);
    if (look.selBg !== 'theme' && look.selBg !== 'accent') fail(`形 ${key}: look.selBg が theme・accent のどちらでもありません`);
    // タブ: 罫の箱（帳面）・ベタ塗り（box-shadow なし）・線で囲む（inset の影）
    const tab = look.tabBorder === 'line' ? 'Ledger' : look.tab === 'none' ? 'Fill' : /1px inset$/.test(look.tab ?? '') ? 'Outline' : null;
    if (!tab) fail(`形 ${key}: look.tab・tabBorder が読めません（${look.tab}・${look.tabBorder}）`);
    const head = { line: 'Line', cut: 'Cut', band: 'Band', plain: 'Plain' }[look.head];
    if (!head) fail(`形 ${key}: look.head が読めません（${look.head}）`);
    return {
      key,
      name: s.name,
      desc: s.desc,
      radius: radius ?? 0,
      radiusLg: radiusLg ?? 0,
      radiusChip: radiusChip ?? 0,
      selAccent: look.selBg === 'accent',
      selBold: weight === '700',
      tab: tab ?? 'Fill',
      paneFrame: String(look.frame ?? '').startsWith('line '),
      head: head ?? 'Plain',
      seal: look.mark === 'seal',
      hardShadow: String(look.shadow ?? '').startsWith('hard'),
    };
  });
  const cut = pxOf(shapeBlocks.get(':root[data-shape="block"]')?.cut);
  if (cut === null) fail('shapes.css の :root[data-shape="block"] の --cut が読めません');
  for (const k of [...STANDARD_SHAPES, DEFAULT_SHAPE, ...fixed.map(([, v]) => v)]) {
    if (!SHAPES[k]) fail(`themelist.js: 形 ${k} が SHAPES にありません`);
  }
  return { defs, standard: STANDARD_SHAPES, def: DEFAULT_SHAPE, fixed, cut: cut ?? 0 };
}

// ---------- 部品の寸法（style.css・shapes.css の規則から引く） ----------

// 値の読み方: px（'30px'）、nth（空白で分けた n 番目の px）、mul（'var(--d, 0) * 16px' の 16）、
// calc（'max(26px, var(--fs-ui) * 1.6 + 4px)' や 'calc(var(--fs-xs) * 1.6 + 2px)' を、文字の段と係数にする）
const readPx = (v) => pxOf(v);
const readNth = (n) => (v) => {
  const tok = String(v ?? '').trim().split(/\s+/)[n];
  return tok === '0' ? 0 : pxOf(tok);
};
const readMul = (v) => {
  const m = /var\(--d, 0\) \* ([\d.]+)px/.exec(v ?? '');
  return m ? +m[1] : null;
};
const readCalc = (v) => {
  const m = /(?:max\(([\d.]+)px,\s*)?(?:calc\()?var\(--fs-(xs|ui)\)(?: \* ([\d.]+))? ([+-]) ([\d.]+)px/.exec(v ?? '');
  if (!m) return null;
  return { base: m[2] === 'xs' ? 'Xs' : 'Ui', k: m[3] === undefined ? 1 : +m[3], add: (m[4] === '-' ? -1 : 1) * +m[5], min: m[1] === undefined ? 0 : +m[1] };
};

// [Rust の名前, 説明, 'themes'・'style'・'shapes' のどれか, セレクタ, プロパティ（-- で始まれば変数）, 読み方]
const FRAME_HEAD = ':root[data-shape="frame"] :is(#statuspane-head, #tagpane-head, #favhead > li, .ip-head)';
const BLOCK_HEAD = ':root[data-shape="block"] :is(#statuspane-head, #tagpane-head, #favhead > li, .ip-head)';
const METRICS = [
  ['FS_XS', '画面の小さい文字（件数・補足・欄の見出し。--fs-xs）', 'themes', ':root', '--fs-xs', readCalc],
  ['FS_SM', '画面のやや小さい文字（--fs-sm）', 'themes', ':root', '--fs-sm', readCalc],
  ['TREE_ROW_H', 'ツリー・お気に入りの行の最小の高さ', 'style', ':is(#list, #favpane) li', 'min-height', readPx],
  ['TREE_INDENT', 'ツリーの 1 段の字下げ', 'style', ':is(#list, #favpane) li', 'padding', readMul],
  ['TAG_ROW_H', 'タグ・ステータスの欄の行の最小の高さ', 'style', '.tag-row', 'min-height', readPx],
  ['STATUS_ROW_H', 'ステータスの欄の 1 行の高さ（文字の段からの式）', 'style', '#statuspane-body', 'height', readCalc],
  ['CHIP_PAD_Y', '札（タグ・ステータス・「+ タグ」）の上下の余白', 'style', '.tag-chip', 'padding', readNth(0)],
  ['CHIP_PAD_X', '札の左右の余白', 'style', '.tag-chip', 'padding', readNth(1)],
  ['CHIP_GAP', '札の中の、印と文字のすき間', 'style', '.tag-chip', 'gap', readPx],
  ['STATUS_CHIP_PAD_LEFT', 'ステータスの札の左の余白（印の分だけ詰める）', 'style', '.e-stchip', 'padding', readNth(3)],
  ['FRAME_BOX_MARGIN_Y', '窓枠: 箱の上の余白（欄の間）', 'shapes', ':root[data-shape="frame"] :is(#favpane, #statuspane, #tagpane)', 'margin', readNth(0)],
  ['FRAME_BOX_MARGIN_X', '窓枠: 箱の左右の余白', 'shapes', ':root[data-shape="frame"] :is(#favpane, #statuspane, #tagpane)', 'margin', readNth(1)],
  ['FRAME_BOX_RADIUS', '窓枠: 箱の角丸', 'shapes', ':root[data-shape="frame"] :is(#favlist, #statuspane-body, #tagpane-body)', 'border-radius', readNth(2)],
  ['FRAME_BOX_PAD_Y', '窓枠: 箱の中身の上下の余白', 'shapes', ':root[data-shape="frame"] :is(#favlist, #statuspane-body, #tagpane-body)', 'padding', readNth(0)],
  ['FRAME_HEAD_H', '窓枠: 箱の見出しの行の高さ（線は行の真ん中）', 'shapes', FRAME_HEAD, 'height', readCalc],
  ['FRAME_HEAD_PAD_X', '窓枠: 見出しの行の左右の余白（線の角から名前まで）', 'shapes', FRAME_HEAD, 'padding', readNth(1)],
  ['FRAME_LABEL_PAD_X', '窓枠: 線を切る名前・件数の左右の余白', 'shapes', FRAME_HEAD + ' > *', 'padding', readNth(1)],
  ['FRAME_COUNT_PAD_X', '窓枠: 線を切る件数の左右の余白', 'shapes', FRAME_HEAD + ' > .n', 'padding', readNth(1)],
  ['BLOCK_HEAD_H', 'ブロック: 欄の見出しの札の高さ', 'shapes', BLOCK_HEAD, 'height', readPx],
  ['BLOCK_HEAD_MARGIN_TOP', 'ブロック: 欄の見出しの上の余白', 'shapes', BLOCK_HEAD, 'margin', readNth(0)],
  ['BLOCK_HEAD_MARGIN_BOTTOM', 'ブロック: 欄の見出しの下の余白', 'shapes', BLOCK_HEAD, 'margin', readNth(2)],
  ['STATUS_BAR_H', '窓枠: 文字数の帯の高さ（--st-h。編集欄の枠の下の線に乗せる）', 'shapes', ':root[data-shape="frame"]', '--st-h', readCalc],
];

function buildMetrics(themeBlocks, styleBlocks, shapeBlocks) {
  const byFile = { themes: themeBlocks, style: styleBlocks, shapes: shapeBlocks };
  return METRICS.map(([name, doc, file, sel, prop, read]) => {
    const decls = byFile[file].get(sel);
    const raw = decls?.[prop.startsWith('--') ? prop.slice(2) : '@' + prop];
    const value = raw === undefined ? null : read(raw);
    if (value === null) fail(`${file}.css の ${sel} { ${prop} } が読めません（${raw ?? '未定義'}）`);
    return { name, doc, value: value ?? 0 };
  });
}

// ---------- 字体（themes.css の :root の --font-gothic・--font-monospace） ----------

// 字体の並びから、名前だけを取り出す（sans-serif などの総称は GPUI に無いので外す）
function readFonts(blocks) {
  const root = blocks.get(':root') ?? {};
  const list = (name) => {
    const names = splitTop(root[name] ?? '')
      .map((f) => f.trim().replace(/^"(.*)"$/, '$1'))
      .filter((f) => f && !['sans-serif', 'serif', 'monospace'].includes(f));
    if (names.length === 0) fail(`themes.css の :root に --${name} がありません`);
    return names;
  };
  return { ui: list('font-gothic'), mono: list('font-monospace') };
}

// ---------- アイコン（icons.js の PATHS と icon() の svg の属性） ----------

// icons.js は document を使う関数を持つが、読み込むだけなら触らない。PATHS は export していないので、末尾に足して読む
async function readIcons(text) {
  if (!text) return [];
  const tmpl = /return `<svg class="ico" ([^>]*)>\$\{PATHS\[name\] \|\| ''\}<\/svg>`/.exec(text);
  if (!tmpl) fail('icons.js の icon() の svg の書き方が読めません');
  // 大きさ（width・height）は描く側で決めるので外す。class・aria は画像には要らない
  const attrs = (tmpl?.[1] ?? '').replace(/\s*(width|height)="\$\{size\}"/g, '').replace(/\s*aria-hidden="true"/, '');
  const mod = await import('data:text/javascript;base64,' + Buffer.from(text + '\nexport { PATHS };\n', 'utf8').toString('base64'));
  const entries = Object.entries(mod.PATHS ?? {});
  if (entries.length === 0) fail('icons.js の PATHS が読めません');
  // GPUI は形だけを使い、色は文字の色で塗る。currentColor は黒にしておく
  return [...entries, ...Object.entries(JADE_RS_ICONS)].map(([name, body]) => ({
    name,
    variant: name.split('-').map((w) => w[0].toUpperCase() + w.slice(1)).join(''),
    svg: `<svg xmlns="http://www.w3.org/2000/svg" ${attrs}>${body}</svg>`.replace(/currentColor/g, '#000'),
  }));
}

// jade-rs だけのアイコン（Electron 版の icons.js の PATHS に無いもの）。PATHS の全部の後ろにつなぐ。形は lucide
const JADE_RS_ICONS = {
  // フォルダの右クリックの「再読み込み」
  'refresh-cw': '<path d="M3 12a9 9 0 0 1 9-9 9.75 9.75 0 0 1 6.74 2.74L21 8"/><path d="M21 3v5h-5"/><path d="M21 12a9 9 0 0 1-9 9 9.75 9.75 0 0 1-6.74-2.74L3 16"/><path d="M8 16H3v5"/>',
};

// ---------- mdcolors.js ----------

// util.js が window を使うので import できない。文字として読む
function readMdColors(text) {
  const section = (name) => {
    const m = new RegExp(`export const ${name} = \\[([\\s\\S]*?)\\n\\](?:\\.map|;)`).exec(text);
    if (!m) fail(`mdcolors.js の ${name} が読めません`);
    return m?.[1] ?? '';
  };
  const keys = [...section('MD_COLORS').matchAll(/\{ key: '(\w+)', label: '([^']+)'/g)].map((m) => [m[1], m[2]]);
  if (keys.length === 0) fail('mdcolors.js の MD_COLORS に項目が読めません');
  const missing = MD_FIELDS.filter((k) => !keys.some(([key]) => key === k));
  if (keys.length > 0 && missing.length > 0) fail(`mdcolors.js の MD_COLORS に ${missing.join('・')} がありません`);
  const schemes = [];
  for (const m of section('PRESET_SCHEMES').matchAll(/\{\s*id:\s*'([^']+)',\s*name:\s*'([^']+)',\s*theme:\s*'([^']+)',\s*colors:\s*\{([^}]*)\}\s*\}/g)) {
    const colors = [...m[4].matchAll(/(\w+):\s*'(#[0-9a-fA-F]{6})'/g)].map((c) => [c[1], parseColor(c[2])]);
    if (colors.length === 0) fail(`mdcolors.js の配色 ${m[1]} の色が読めません`);
    schemes.push({ id: m[1], name: m[2], theme: m[3], colors });
  }
  if (schemes.length === 0) fail('mdcolors.js の PRESET_SCHEMES に配色が読めません');
  return { keys, schemes };
}

// ---------- Rust の書き出し（rustfmt を通した後と同じ形） ----------

const q = (s) => '"' + String(s).replace(/\\/g, '\\\\').replace(/"/g, '\\"') + '"';
// 画面に出す名前・説明。日本語なら訳を引く印（n_。docs/i18n.md）を付ける。描く所が tr で英語を引く
const tq = (s) => (/[\u3040-\u30ff\u3400-\u9fff]/.test(String(s)) ? `crate::i18n::n_(${q(s)})` : q(s));

// 帳面の枠のあるボタンのずらした影（themes.css の規則の box-shadow: 2px 2px 0 #c4c4c4）を [x, y, 色] にする
function readLedgerRaised(blocks) {
  const sel = ':root[data-theme="ledger"] :is(.dlg-foot, .set-row, .welcome-buttons, .e-outdated, .e-broken) > button:not(:disabled)';
  const v = blocks.get(sel)?.['@box-shadow'];
  const m = /^(-?[\d.]+)px\s+(-?[\d.]+)px\s+0(?:px)?\s+(#[0-9a-fA-F]{3,6})$/.exec(v ?? '');
  if (!m) {
    fail(`themes.css: 帳面のボタンの影（${sel} の box-shadow）が読めません（${v ?? '未定義'}）`);
    return [0, 0, 0];
  }
  return [+m[1], +m[2], parseColor(m[3])];
}

// 帳面のテーマの表の枠（themes.css の .theme-table: border 1px solid #858585・border-left-width 3px）を [色, 左の太さ] にする
function readLedgerTable(blocks) {
  const v = blocks.get(':root[data-theme="ledger"] .theme-table') ?? {};
  const m = /^1px\s+solid\s+(#[0-9a-fA-F]{3,6})$/.exec(v['@border'] ?? '');
  const left = /^([\d.]+)px$/.exec(v['@border-left-width'] ?? '');
  if (!m || !left) {
    fail(`themes.css: 帳面のテーマの表の枠（.theme-table の border・border-left-width）が読めません（${v['@border']}・${v['@border-left-width']}）`);
    return [0, 0];
  }
  return [parseColor(m[1]), +left[1]];
}

// 帳面の入力欄のフォーカスの輪（themes.css の --focus-ring: 0 0 0 Npx var(--accent)）の広がり N（px）
function readLedgerFocusRing(blocks) {
  const v = blocks.get(':root[data-theme="ledger"]')?.['focus-ring'];
  const m = /^0\s+0\s+0\s+([\d.]+)px\s+var\(--accent\)$/.exec(v ?? '');
  if (!m) {
    fail(`themes.css: 帳面のフォーカスの輪（--focus-ring）が読めません（${v ?? '未定義'}）`);
    return 0;
  }
  return +m[1];
}

// 帳面の「済」の角印（themes.css の .st・.st-done・.st-done::before）を、傾けて描くための SVG にする。
// 字の形は SVG の text で、GPUI の SVG の描き方（usvg）が入っている字体（BIZ UDPGothic）から描く（字の形は写さない）。
// 戻り値: { deg: 傾き, outline: 枠と字の SVG, fill: 地の SVG }（どちらも 1 色。色は描く側が付ける）
function readLedgerSeal(blocks) {
  const st = blocks.get(':root[data-theme="ledger"] .st') ?? {};
  const done = blocks.get(':root[data-theme="ledger"] .st-done') ?? {};
  const ch = /^'(.)'$/.exec(blocks.get(':root[data-theme="ledger"] .st-done::before')?.['@content'] ?? '')?.[1];
  const han = /max\((\d+(?:\.\d+)?)px/.exec(st.han ?? '')?.[1];
  const stroke = /^([\d.]+)px\s+solid/.exec(st['@border'] ?? '')?.[1];
  const font = /^(\d{3})\s+max\(([\d.]+)px,[^/]*\)\/1\s+"([^"]+)"/.exec(st['@font'] ?? '');
  const deg = /^rotate\((-?[\d.]+)deg\)$/.exec(done['@transform'] ?? '')?.[1];
  if (!ch || !han || !stroke || !font || !deg) {
    fail(`themes.css: 帳面の済の角印（.st の --han・border・font、.st-done の transform、::before の content）が読めません`);
    return { deg: 0, outline: '', fill: '' };
  }
  const h = +han;
  const s = +stroke;
  const svg = (body) => `<svg xmlns="http://www.w3.org/2000/svg" width="${h}" height="${h}" viewBox="0 0 ${h} ${h}">${body}</svg>`;
  return {
    deg: +deg,
    outline: svg(
      `<rect x="${s / 2}" y="${s / 2}" width="${h - s}" height="${h - s}" fill="none" stroke="#000" stroke-width="${s}"/>` +
        `<text x="${h / 2}" y="${h / 2}" text-anchor="middle" dominant-baseline="central" font-family="${font[3]}" font-weight="${font[1]}" font-size="${font[2]}" fill="#000">${ch}</text>`,
    ),
    fill: svg(`<rect width="${h}" height="${h}" fill="#000"/>`),
  };
}

function emit(themes, glassThemes, md, fonts, raised, table, seal, accents) {
  const o = [];
  const line = (indent, text) => o.push('    '.repeat(indent) + text);
  o.push('//! 生成: tools/gen-themes.mjs（出典: Electron 版の themes.css・shapes.css・style.css・themelist.js・mdcolors.js）。手で書き換えない');
  o.push('');
  // 表のうち、まだ画面で使っていない欄（side_dark・標準の配色の theme・組 A〜E が使う色など）がある
  o.push('#![allow(dead_code)]');
  o.push('');
  o.push('/// テーマ 1 つ。色は 0xRRGGBBAA');
  o.push('pub struct Theme {');
  line(1, "/// 設定ファイルの theme と同じ");
  line(1, "pub key: &'static str,");
  line(1, '/// 画面に出す名前');
  line(1, "pub name: &'static str,");
  line(1, '/// --scheme が dark');
  line(1, 'pub dark: bool,');
  line(1, '/// --side-scheme が dark');
  line(1, 'pub side_dark: bool,');
  line(1, '/// 見出しとタイトルの太さ（--weight-title）');
  line(1, 'pub weight_title: u16,');
  line(1, '/// 見本の色（サイドバー・本文・強調色）');
  line(1, 'pub swatch: [u32; 3],');
  line(1, 'pub c: Colors,');
  line(1, '/// 書式の色の既定');
  line(1, 'pub md: MdColors,');
  line(1, '/// テーマが字体の並びの頭に足す字体（--font-ui の引用符の名前。帳面の BIZ UDPGothic）');
  line(1, "pub fonts: &'static [&'static str],");
  line(1, '/// 形のための色（shapes.css の color-mix の式を、このテーマの色で計算したもの）');
  line(1, 'pub sh: ShapeColors,');
  line(1, '/// コールアウトの種類の色（style.css の --co。テーマの上書きを重ねたもの）');
  line(1, 'pub co: Callouts,');
  line(1, '/// 浮く物の影（--shadow の層。帳面はぼかさない影）');
  line(1, "pub shadow: &'static [ShadowLayer],");
  o.push('}');
  o.push('');
  o.push('pub struct Callouts {');
  for (const k of CALLOUT_KINDS) line(1, `pub ${k}: u32,`);
  o.push('}');
  o.push('');
  o.push('/// 影の 1 層（box-shadow の x y ぼかし 広がり 色。px）');
  o.push('pub struct ShadowLayer {');
  for (const f of ['x', 'y', 'blur', 'spread']) line(1, `pub ${f}: f32,`);
  line(1, 'pub color: u32,');
  o.push('}');
  o.push('');
  o.push('pub struct Colors {');
  for (const [f] of COLOR_FIELDS) line(1, `pub ${f}: u32,`);
  line(1, 'pub syn: Syntax,');
  o.push('}');
  o.push('');
  o.push('pub struct Syntax {');
  for (const [f] of SYN_FIELDS) line(1, `pub ${f}: u32,`);
  o.push('}');
  o.push('');
  o.push('#[derive(Clone, Copy)]');
  o.push('pub struct MdColors {');
  for (const f of MD_FIELDS) line(1, `pub ${f}: u32,`);
  o.push('}');
  o.push('');
  o.push('pub struct ShapeColors {');
  for (const [f] of SHAPE_COLOR_FIELDS) line(1, `pub ${f}: u32,`);
  o.push('}');
  o.push('');
  o.push('pub struct Scheme {');
  line(1, "pub id: &'static str,");
  line(1, "pub name: &'static str,");
  line(1, '/// 保存したときのテーマ（一覧に名前を添えるだけで、どのテーマでも選べる）');
  line(1, "pub theme: &'static str,");
  line(1, "pub colors: &'static [(&'static str, u32)],");
  o.push('}');
  o.push('');
  emitThemes(o, line, 'THEMES', 'すりガラスがオフのときの色（不透明）', themes);
  o.push('');
  o.push('/// jade-rs で出さないテーマ（Electron 版にはある）と、設定に残っていたときに読み替える先（tools/theme-css.mjs の DROPPED_THEMES）');
  const dropped = Object.entries(DROPPED_THEMES);
  o.push(`pub const DROPPED_THEMES: [(&str, &str); ${dropped.length}] = [${dropped.map(([k, v]) => `(${q(k)}, ${q(v)})`).join(', ')}];`);
  o.push('');
  emitThemes(o, line, 'GLASS_THEMES', 'すりガラスがオンのときの色（地色が半透明。並びは THEMES と同じ）', glassThemes);
  o.push('');
  o.push('/// 強調の色の候補（設定の accentColor の値と、画面に出す名前。jade-rs だけ。accents.css）。翡翠（既定の "jade"）は含めない');
  o.push(`pub const ACCENTS: [(&str, &str); ${accents.list.length}] = [${accents.list.map((a) => `(${q(a.key)}, ${q(a.label)})`).join(', ')}];`);
  o.push('');
  o.push('/// ACCENT_THEMES・ACCENT_GLASS_THEMES の各行の、強調の色の候補');
  o.push(`pub const ACCENT_OF: [&str; ${accents.of.length}] = [${accents.of.map(q).join(', ')}];`);
  o.push('');
  emitThemes(o, line, 'ACCENT_THEMES', '強調の色を当てた Light・Dark（すりガラスがオフ。並びは ACCENT_OF と同じ）', accents.solid);
  o.push('');
  emitThemes(o, line, 'ACCENT_GLASS_THEMES', '強調の色を当てた Light・Dark（すりガラスがオン。並びは ACCENT_OF と同じ）', accents.glass);
  o.push('');
  o.push('/// 帳面の枠のあるボタンのずらした影（ぼかさない。x・y と色。themes.css の .dlg-foot > button などの box-shadow）');
  o.push(`pub const LEDGER_RAISED: (f32, f32, u32) = (${f32(raised[0])}, ${f32(raised[1])}, ${hex(raised[2])});`);
  o.push('');
  o.push('/// 帳面の入力欄のフォーカスの輪の広がり（px。themes.css の --focus-ring: 0 0 0 Npx var(--accent)）');
  o.push(`pub const LEDGER_FOCUS_RING: f32 = ${f32(focusRing)};`);
  o.push('');
  o.push('/// 帳面の「済」の角印の傾き（度）と、1 色の SVG（枠と字・地）。themes.css の .st・.st-done から作る');
  o.push(`pub const LEDGER_SEAL_DEG: f32 = ${f32(seal.deg)};`);
  o.push(`pub const LEDGER_SEAL_OUTLINE_SVG: &str = ${q(seal.outline)};`);
  o.push(`pub const LEDGER_SEAL_FILL_SVG: &str = ${q(seal.fill)};`);
  o.push('');
  o.push('/// 帳面のテーマの表の枠の色と、左の罫の太さ（themes.css の .theme-table）');
  o.push(`pub const LEDGER_TABLE: (u32, f32) = (${hex(table[0])}, ${f32(table[1])});`);
  o.push('');
  o.push('/// 画面の字体の並び（--font-gothic。先頭が無ければ次を使う）');
  o.push(`pub const FONT_UI: [&str; ${fonts.ui.length}] = [${fonts.ui.map(q).join(', ')}];`);
  o.push('');
  o.push('/// 等幅の字体の並び（--font-monospace）');
  o.push(`pub const FONT_MONO: [&str; ${fonts.mono.length}] = [${fonts.mono.map(q).join(', ')}];`);
  o.push('');
  o.push('/// 書式の色の項目（キーと画面に出す名前。mdColors の項目の並び）');
  o.push(`pub const MD_KEYS: [(&str, &str); ${md.keys.length}] = [`);
  for (const [k, label] of md.keys) line(1, `(${q(k)}, ${tq(label)}),`);
  o.push('];');
  o.push('');
  o.push('/// 標準の配色');
  o.push(`pub const PRESET_SCHEMES: [Scheme; ${md.schemes.length}] = [`);
  for (const s of md.schemes) {
    line(1, 'Scheme {');
    line(2, `id: ${q(s.id)},`);
    line(2, `name: ${tq(s.name)},`);
    line(2, `theme: ${q(s.theme)},`);
    line(2, 'colors: &[');
    for (const [k, v] of s.colors) line(3, `(${q(k)}, ${hex(v)}),`);
    line(2, '],');
    line(1, '},');
  }
  o.push('];');
  return o.join('\n') + '\n';
}

function emitThemes(o, line, name, doc, themes) {
  o.push(`/// ${doc}`);
  o.push(`pub const ${name}: [Theme; ${themes.length}] = [`);
  for (const t of themes) {
    line(1, 'Theme {');
    line(2, `key: ${q(t.key)},`);
    line(2, `name: ${tq(t.name)},`);
    line(2, `dark: ${t.dark},`);
    line(2, `side_dark: ${t.sideDark},`);
    line(2, `weight_title: ${t.weightTitle},`);
    line(2, `swatch: [${t.swatch.map(hex).join(', ')}],`);
    line(2, 'c: Colors {');
    for (const [f] of COLOR_FIELDS) line(3, `${f}: ${hex(t.c[f])},`);
    line(3, 'syn: Syntax {');
    for (const [f] of SYN_FIELDS) line(4, `${f}: ${hex(t.syn[f])},`);
    line(3, '},');
    line(2, '},');
    line(2, `fonts: &[${t.fonts.map(q).join(', ')}],`);
    line(2, 'md: MdColors {');
    for (const f of MD_FIELDS) line(3, `${f}: ${hex(t.md[f])},`);
    line(2, '},');
    line(2, 'sh: ShapeColors {');
    for (const [f] of SHAPE_COLOR_FIELDS) line(3, `${f}: ${hex(t.sh[f])},`);
    line(2, '},');
    line(2, 'co: Callouts {');
    for (const k of CALLOUT_KINDS) line(3, `${k}: ${hex(t.co[k])},`);
    line(2, '},');
    line(2, 'shadow: &[');
    for (const s of t.shadow) {
      line(3, 'ShadowLayer {');
      for (const f of ['x', 'y', 'blur', 'spread']) line(4, `${f}: ${f32(s[f])},`);
      line(4, `color: ${hex(s.color)},`);
      line(3, '},');
    }
    line(2, '],');
    line(1, '},');
  }
  o.push('];');
}

// 小数の px を Rust の f32 の書き方にする（4 → 4.0）
const f32 = (n) => (Number.isInteger(n) ? `${n}.0` : String(n));

function emitShapes(sh, metrics) {
  const o = [];
  const line = (indent, text) => o.push('    '.repeat(indent) + text);
  o.push('//! 生成: tools/gen-themes.mjs（出典: Electron 版の themelist.js の SHAPES と、shapes.css・themes.css の形の変数）。手で書き換えない');
  o.push('');
  // 宣言のうち、まだ画面で使っていない欄（角印・ぼかさない影・縦書きの帯など）がある
  o.push('#![allow(dead_code)]');
  o.push('');
  o.push('/// 選択中のタブの示し方（look.tab・tabBorder）');
  o.push('#[derive(Clone, Copy, PartialEq, Eq, Debug)]');
  o.push('pub enum TabLook {');
  line(1, '/// 線で囲んだ小さな箱（窓枠）');
  line(1, 'Outline,');
  line(1, '/// 強調色のベタ塗り（ブロック）');
  line(1, 'Fill,');
  line(1, '/// 罫の箱を並べ、選択中は紙の色（帳面）');
  line(1, 'Ledger,');
  o.push('}');
  o.push('');
  o.push('/// 欄の見出しの形（look.head）');
  o.push('#[derive(Clone, Copy, PartialEq, Eq, Debug)]');
  o.push('pub enum Head {');
  line(1, '/// 枠の線の上に名前');
  line(1, 'Line,');
  line(1, '/// 端を斜めに切った札');
  line(1, 'Cut,');
  line(1, '/// 縦書きの帯');
  line(1, 'Band,');
  line(1, '/// 文字だけ');
  line(1, 'Plain,');
  o.push('}');
  o.push('');
  o.push('/// 形 1 つ');
  o.push('pub struct ShapeDef {');
  line(1, '/// 設定ファイルの shape と同じ');
  line(1, "pub key: &'static str,");
  line(1, "pub name: &'static str,");
  line(1, "pub desc: &'static str,");
  line(1, '/// --radius（ボタン・入力欄・一覧の行）');
  line(1, 'pub radius: f32,');
  line(1, '/// --radius-lg（浮く物・ダイアログ）');
  line(1, 'pub radius_lg: f32,');
  line(1, '/// --radius-chip（タグ・ステータスの札。標準テーマの既定は丸薬形）');
  line(1, 'pub radius_chip: f32,');
  line(1, '/// 選択中のメモを強調色で塗る（look.selBg が accent。でなければテーマの選択の色）');
  line(1, 'pub sel_accent: bool,');
  line(1, '/// 選択中のメモを太字にする（look.sel の太さが 700）');
  line(1, 'pub sel_bold: bool,');
  line(1, 'pub tab: TabLook,');
  line(1, '/// 編集欄を線の枠で囲む（look.frame が line）');
  line(1, 'pub pane_frame: bool,');
  line(1, 'pub head: Head,');
  line(1, '/// 状態の印を 1 文字の角印にする（look.mark が seal）');
  line(1, 'pub seal: bool,');
  line(1, '/// 浮く物の影がぼかさない影（look.shadow が hard）');
  line(1, 'pub hard_shadow: bool,');
  o.push('}');
  o.push('');
  o.push(`pub const SHAPES: [ShapeDef; ${sh.defs.length}] = [`);
  for (const d of sh.defs) {
    line(1, 'ShapeDef {');
    line(2, `key: ${q(d.key)},`);
    line(2, `name: ${tq(d.name)},`);
    line(2, `desc: ${tq(d.desc)},`);
    line(2, `radius: ${f32(d.radius)},`);
    line(2, `radius_lg: ${f32(d.radiusLg)},`);
    line(2, `radius_chip: ${f32(d.radiusChip)},`);
    line(2, `sel_accent: ${d.selAccent},`);
    line(2, `sel_bold: ${d.selBold},`);
    line(2, `tab: TabLook::${d.tab},`);
    line(2, `pane_frame: ${d.paneFrame},`);
    line(2, `head: Head::${d.head},`);
    line(2, `seal: ${d.seal},`);
    line(2, `hard_shadow: ${d.hardShadow},`);
    line(1, '},');
  }
  o.push('];');
  o.push('');
  o.push('/// 標準テーマで選べる形（設定画面の並び）');
  o.push(`pub const STANDARD_SHAPES: [&str; ${sh.standard.length}] = [${sh.standard.map(q).join(', ')}];`);
  o.push('');
  o.push('/// 既定の形（設定に shape が無い・知らない値のとき）');
  o.push(`pub const DEFAULT_SHAPE: &str = ${q(sh.def)};`);
  o.push('');
  o.push('/// 形を決めているテーマ（テーマ, 形）。このテーマの間は、選んだ形によらずこの形');
  o.push(`pub const FIXED_SHAPES: [(&str, &str); ${sh.fixed.length}] = [${sh.fixed.map(([t, k]) => `(${q(t)}, ${q(k)})`).join(', ')}];`);
  o.push('');
  o.push('/// ブロックの斜めの切り口の幅（--cut）');
  o.push(`pub const CUT: f32 = ${f32(sh.cut)};`);
  o.push('');
  o.push('/// 式の元にする文字の段（--fs-xs・--fs-ui）');
  o.push('#[derive(Clone, Copy, PartialEq, Eq, Debug)]');
  o.push('pub enum Fs {');
  line(1, 'Xs,');
  line(1, 'Ui,');
  o.push('}');
  o.push('');
  o.push('/// 文字の段から決まる寸法: max(min, 段 × k + add)（px）');
  o.push('#[derive(Clone, Copy, PartialEq, Debug)]');
  o.push('pub struct FsCalc {');
  line(1, 'pub base: Fs,');
  line(1, 'pub k: f32,');
  line(1, 'pub add: f32,');
  line(1, 'pub min: f32,');
  o.push('}');
  for (const m of metrics) {
    o.push('');
    o.push(`/// ${m.doc}`);
    if (typeof m.value === 'number') {
      o.push(`pub const ${m.name}: f32 = ${f32(m.value)};`);
    } else {
      o.push(`pub const ${m.name}: FsCalc = FsCalc {`);
      line(1, `base: Fs::${m.value.base},`);
      line(1, `k: ${f32(m.value.k)},`);
      line(1, `add: ${f32(m.value.add)},`);
      line(1, `min: ${f32(m.value.min)},`);
      o.push('};');
    }
  }
  return o.join('\n') + '\n';
}

function emitIcons(icons) {
  const o = [];
  const line = (indent, text) => o.push('    '.repeat(indent) + text);
  o.push('//! 生成: tools/gen-themes.mjs（出典: Electron 版の icons.js の PATHS）。手で書き換えない');
  o.push('');
  // PATHS の全部を持つので、まだ画面で使っていないアイコンがある（組 A〜E が使う）
  o.push('#![allow(dead_code)]');
  o.push('');
  o.push('/// 線のアイコン（icons.js の PATHS の名前。並びも同じ）');
  o.push('#[derive(Clone, Copy, PartialEq, Eq, Debug)]');
  o.push('pub enum Icon {');
  for (const i of icons) line(1, `${i.variant},`);
  o.push('}');
  o.push('');
  o.push('/// （icons.js の名前, SVG）。並びは Icon と同じ。SVG は assets/icons/<名前>.svg');
  o.push(`pub const ICONS: [(&str, &str); ${icons.length}] = [`);
  for (const i of icons) line(1, `(${q(i.name)}, include_str!("../assets/icons/${i.name}.svg")),`);
  o.push('];');
  return o.join('\n') + '\n';
}

// ---------- 実行 ----------

const electronCss = readSource('themes.css');
const themeMod = await readThemeModule(readSource('themelist.js'));
const electronList = readThemeList(themeMod);
// jade-rs で出さないテーマ（theme-css.mjs の DROPPED_THEMES）を、表・形・上書きの全部から外す。
//   Electron 版から消えた名前・読み替える先が出すテーマでない名前は、一覧が古いので止める
for (const [key, to] of Object.entries(DROPPED_THEMES)) {
  if (electronList.length === 0) break;
  if (!electronList.some((t) => t.key === key)) fail(`theme-css.mjs の DROPPED_THEMES: ${key} が themelist.js の THEMES にありません（外してください）`);
  if (to in DROPPED_THEMES || !electronList.some((t) => t.key === to)) fail(`theme-css.mjs の DROPPED_THEMES: ${key} の読み替える先 ${to} が、出すテーマにありません`);
}
const list = electronList.filter((t) => !(t.key in DROPPED_THEMES));
const md = readMdColors(readSource('mdcolors.js'));
// jade-rs でわざと違える値（apps/jade-gpui/themes/overrides.css。tools/theme-overrides.mjs）。Electron 版の規則の後ろにつなぐ
const overridesPath = path.join(srcDir, '..', 'themes', 'overrides.css');
const overrides = existsSync(overridesPath)
  ? readOverrides(readFileSync(overridesPath, 'utf8'), parseBlocks(electronCss), list.map((t) => t.key))
  : { rows: [], errors: [`${overridesPath} がありません`], css: '' };
for (const e of overrides.errors) fail(e);
const blocks = parseBlocks(electronCss + '\n' + overrides.css);
const shapeBlocks = parseBlocks(readSource('shapes.css'));
const styleBlocks = parseBlocks(readSource('style.css'));
const themes = list.map((e) => buildTheme(e, blocks, shapeBlocks, styleBlocks, false)).filter(Boolean);
const glassThemes = list.map((e) => buildTheme(e, blocks, shapeBlocks, styleBlocks, true)).filter(Boolean);
// 強調の色（apps/jade-gpui/themes/accents.css。jade-rs だけの設定 accentColor）。Light・Dark の色に候補のブロックを重ね、同じ計算でテーマにする
const accents = readAccents();
function readAccents() {
  const file = path.join(srcDir, '..', 'themes', 'accents.css');
  if (!existsSync(file)) return { list: [], solid: [], glass: [], of: [] };
  const ab = parseBlocks(readFileSync(file, 'utf8'));
  const palette = ab.get(':root') ?? {};
  const NAME = /^:root\[data-accent="([^"]+)"\]$/;
  const cands = [...ab].filter(([s]) => NAME.test(s)).map(([s, v]) => ({ key: NAME.exec(s)[1], label: v.label }));
  const out = { list: cands, solid: [], glass: [], of: [] };
  for (const [sel] of ab) {
    if (sel === ':root' || NAME.test(sel)) continue;
    const m = /^:root\[data-theme="(light|dark)"\]\[data-accent="([^"]+)"\]$/.exec(sel);
    if (!m || !cands.some((a) => a.key === m[2])) fail(`accents.css: ${sel} は使えないセレクタです（Light・Dark と、名前のある候補だけ）`);
  }
  for (const a of cands) {
    if (!a.label) fail(`accents.css: 候補 ${a.key} に --label がありません`);
    for (const key of ['light', 'dark']) {
      const sel = `:root[data-theme="${key}"][data-accent="${a.key}"]`;
      const blk = ab.get(sel);
      if (!blk) {
        fail(`accents.css: ${sel} がありません`);
        continue;
      }
      // 候補が決める変数は、テーマにある変数だけ（綴りの誤りで、黙って効かない変数を作らない）
      const known = themeVars(blocks, key, false);
      for (const name of Object.keys(blk)) if (!(name in known)) fail(`accents.css: ${sel} の --${name} は、テーマ ${key} に無い変数です`);
      const own = `:root[data-theme="${key}"]`;
      const with_ = new Map(blocks);
      with_.set(own, { ...(blocks.get(own) ?? {}), ...palette, ...blk });
      const entry = list.find((t) => t.key === key);
      out.solid.push(buildTheme(entry, with_, shapeBlocks, styleBlocks, false));
      out.glass.push(buildTheme(entry, with_, shapeBlocks, styleBlocks, true));
      out.of.push(a.key);
    }
  }
  return out;
}
const shapes = buildShapes(themeMod, list, shapeBlocks, blocks);
const metrics = buildMetrics(blocks, styleBlocks, shapeBlocks);
const fonts = readFonts(blocks);
const icons = await readIcons(readSource('icons.js'));

const raised = readLedgerRaised(blocks);
const table = readLedgerTable(blocks);
const focusRing = readLedgerFocusRing(blocks);
const seal = readLedgerSeal(blocks);

if (errors.length > 0) {
  for (const e of errors) console.error(`エラー: ${e}`);
  process.exit(1);
}

// Rust の表は rustfmt を通してから書く（cargo fmt をかけても変わらない形にするため。手で rustfmt の形をまねると、長さの境目でずれる）
function rustfmt(text) {
  const r = spawnSync('rustfmt', ['--edition', '2024', '--emit', 'stdout'], { input: text, encoding: 'utf8' });
  if (r.status !== 0) {
    console.error(`エラー: rustfmt で整えられません（${r.error?.message ?? r.stderr}）`);
    process.exit(1);
  }
  return r.stdout.replace(/\r\n/g, '\n');
}

const outputs = [
  [outPath, rustfmt(emit(themes, glassThemes, md, fonts, raised, table, seal, accents))],
  [shapesOutPath, rustfmt(emitShapes(shapes, metrics))],
  [iconsOutPath, rustfmt(emitIcons(icons))],
  [overridesTsvPath, overridesTsv(overrides.rows)],
  ...icons.map((i) => [path.join(iconsDir, `${i.name}.svg`), i.svg + '\n']),
];
// アイコンの置き場には、生成した SVG だけを置く（PATHS から消えた名前の SVG は残さない）
const stale = existsSync(iconsDir) ? readdirSync(iconsDir).filter((f) => !icons.some((i) => `${i.name}.svg` === f)) : [];
const summary = `${themes.length} テーマ・${md.schemes.length} 配色・${shapes.defs.length} 形・寸法 ${metrics.length}・アイコン ${icons.length}`;
if (check) {
  let same = stale.length === 0;
  for (const f of stale) console.error(`${path.join(iconsDir, f)} は icons.js の PATHS にありません。node tools/gen-themes.mjs で作り直してください`);
  for (const [file, text] of outputs) {
    const now = existsSync(file) ? readFileSync(file, 'utf8').replace(/\r\n/g, '\n') : null;
    if (now !== text) {
      console.error(`${file} が、出典から作った表と違います。node tools/gen-themes.mjs で作り直してください`);
      same = false;
    }
  }
  if (!same) process.exit(1);
  console.log(`表は出典と一致しています（${summary}）`);
} else {
  mkdirSync(iconsDir, { recursive: true });
  for (const f of stale) rmSync(path.join(iconsDir, f));
  // 中身が同じなら書かない。書くときは、今のファイルの改行（git の autocrlf で CRLF のことがある）に合わせる。
  //   合わせないと、改行の違いだけで git に「変更あり」と出た
  let written = 0;
  for (const [file, text] of outputs) {
    const now = existsSync(file) ? readFileSync(file, 'utf8') : null;
    if (now !== null && now.replace(/\r\n/g, '\n') === text) continue;
    writeFileSync(file, now?.includes('\r\n') ? text.replace(/\n/g, '\r\n') : text, 'utf8');
    written++;
  }
  console.log(`themes_gen.rs・shapes_gen.rs・icons_gen.rs・assets/icons を作りました（${summary}。中身が変わって書き換えたファイル ${written}）`);
}
