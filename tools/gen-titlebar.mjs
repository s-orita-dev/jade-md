// Electron 版 Jade のタイトルバー（自前のヘッダー）の寸法・形ごとの違い・アイコンを、jade-gpui の Rust の表にする道具。
//   出力: apps/jade-gpui/src/titlebar_gen.rs
//
//   node tools/gen-titlebar.mjs [Jade のフォルダ]          表を書き出す
//   node tools/gen-titlebar.mjs --check [Jade のフォルダ]  書かずに、今の表と照らし合わせる（違えば終了コード 1）
//
// Jade のフォルダは、引数 → 環境変数 JADE_DIR → C:\projects\Jade の順で決める（gen-themes.mjs と同じ）。
// 出典（読むだけ）: renderer/style.css のタイトルバーの規則・shapes.css の窓枠・ブロック・themes.css の Ledger・
// themes.css の --fs-sm・--fs-xs・jade.svg。
// 値は (ファイル, セレクタ, プロパティ) で引き、1 つでも無ければ場所を出して終了コード 1 で止まる（黙って既定値にしない）。

import { existsSync, readFileSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const args = process.argv.slice(2);
const check = args.includes('--check');
const jadeDir = args.find((a) => !a.startsWith('--')) ?? process.env.JADE_DIR ?? 'C:\\projects\\Jade';
const outPath = path.join(path.dirname(fileURLToPath(import.meta.url)), '..', 'apps', 'jade-gpui', 'src', 'titlebar_gen.rs');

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

// ---------- CSS の規則を (セレクタ, プロパティ) で引く ----------

// コメントを除き、最上位のブロックを { セレクタ（空白をそろえたもの）: { プロパティ: 値 } } にする（後の宣言が勝つ）
function parseRules(css) {
  const rules = new Map();
  const body = css.replace(/\/\*[\s\S]*?\*\//g, '');
  for (const m of body.matchAll(/([^{}]+)\{([^{}]*)\}/g)) {
    const selector = m[1].trim().replace(/\s+/g, ' ');
    const decls = rules.get(selector) ?? {};
    for (const decl of m[2].split(';')) {
      const d = /^\s*(--[\w-]+|[a-z][\w-]*)\s*:\s*([\s\S]+?)\s*$/.exec(decl);
      if (d) decls[d[1]] = d[2];
    }
    rules.set(selector, decls);
  }
  return rules;
}

const sources = {
  'style.css': parseRules(readSource('style.css')),
  'shapes.css': parseRules(readSource('shapes.css')),
  'themes.css': parseRules(readSource('themes.css')),
};

// 宣言の値（文字のまま）。無ければ場所を出して止める
function decl(file, selector, prop) {
  const v = sources[file].get(selector)?.[prop];
  if (v === undefined) fail(`${file} の「${selector}」に ${prop} がありません`);
  return v ?? '';
}

// 値を空白で分けた n 番目（括弧の中の空白では分けない）
function token(value, n) {
  const out = [];
  let depth = 0;
  let cur = '';
  for (const ch of value) {
    if (ch === '(') depth++;
    if (ch === ')') depth--;
    if (/\s/.test(ch) && depth === 0) {
      if (cur) out.push(cur);
      cur = '';
    } else cur += ch;
  }
  if (cur) out.push(cur);
  return out[n] ?? '';
}

// 12px → 12。0 → 0。読めなければ止める
function px(text, where) {
  const m = /^(-?[\d.]+)(px)?$/.exec(String(text).trim());
  if (!m || (m[2] === undefined && +m[1] !== 0)) {
    fail(`${where}: px の値として読めません（${text}）`);
    return 0;
  }
  return +m[1];
}
// .08em → 0.08
function em(text, where) {
  const m = /^([\d.]+)em$/.exec(String(text).trim());
  if (!m) fail(`${where}: em の値として読めません（${text}）`);
  return m ? +m[1] : 0;
}
// #e81123 → 0xe81123ff
function color(text, where) {
  const m = /^#([0-9a-f]{6})$/i.exec(String(text).trim());
  if (!m) fail(`${where}: #rrggbb の色として読めません（${text}）`);
  return m ? parseInt(m[1] + 'ff', 16) : 0;
}
// 宣言が、決まった値であることを確かめる（形の違いを読み違えていないかの照合）
function expect(file, selector, prop, want) {
  const v = decl(file, selector, prop);
  if (v && v !== want) fail(`${file} の「${selector}」の ${prop} が「${want}」ではありません（${v}）。tools/gen-titlebar.mjs の読み方を見直してください`);
}

// ---------- 基本（style.css） ----------

const S = 'style.css';
const tb = '#titlebar';
const flexBasis = (v, where) => px(token(v, 2), where);
const cols = decl(S, tb, 'grid-template-columns'); // minmax(180px, 1fr) minmax(0, 560px) minmax(180px, 1fr)
const colm = /^minmax\((\d+)px, 1fr\) minmax\(0, (\d+)px\) minmax\(\1px, 1fr\)$/.exec(cols);
if (!colm) fail(`style.css の #titlebar の grid-template-columns が読めません（${cols}）`);
expect(S, tb, 'border-bottom', '1px solid var(--line)');
expect(S, '#cmd-crumb', 'background', 'var(--input-bg)');
expect(S, '#cmd-crumb', 'color', 'var(--sub)');
expect(S, '#cmd-crumb, #cmd-input', 'border-radius', 'var(--radius-lg)');
expect(S, '.win-btn:hover', 'background', 'var(--hover)');
expect(S, '.iconbtn', 'color', 'var(--sub)');
expect(S, '.iconbtn:hover', 'background', 'var(--hover)');
expect(S, '#cmd-crumb .sep', 'opacity', '.7');
const crumbPad = decl(S, '#cmd-crumb', 'padding'); // 0 10px
const iconPad = decl(S, '.tb-actions .iconbtn', 'padding'); // 4px 6px
const winPad = decl(S, '.win-btn', 'padding'); // 6px 0 0
const brandPad = decl(S, '.tb-brand', 'padding'); // 0 14px
const fsOf = (name) => {
  const v = decl('themes.css', ':root', `--fs-${name}`); // max(12px, calc(var(--fs-ui) - 1px))
  const m = /^max\((\d+)px, calc\(var\(--fs-ui\) - (\d+)px\)\)$/.exec(v);
  if (!m) fail(`themes.css の --fs-${name} が読めません（${v}）`);
  return m ? [+m[1], +m[2]] : [0, 0];
};
const base = {
  height: flexBasis(decl(S, tb, 'flex'), '#titlebar flex'),
  sideMin: colm ? +colm[1] : 0,
  centerMax: colm ? +colm[2] : 0,
  brandPadX: px(token(brandPad, 1), '.tb-brand padding'),
  logo: px(decl(S, '.tb-brand .app-logo', 'width'), '.app-logo width'),
  logoGap: px(decl(S, '.tb-brand .app-logo', 'margin-right'), '.app-logo margin-right'),
  titleWeight: +decl(S, '.tb-brand .app-title', 'font-weight'),
  crumbH: px(decl(S, '#cmd-crumb, #cmd-input', 'height'), '#cmd-crumb height'),
  crumbPadX: px(token(crumbPad, 1), '#cmd-crumb padding'),
  crumbGap: px(decl(S, '#cmd-crumb', 'gap'), '#cmd-crumb gap'),
  kbdGap: px(decl(S, '#cmd-crumb kbd', 'margin-left'), '#cmd-crumb kbd margin-left'),
  actionsGap: px(decl(S, '.tb-actions', 'gap'), '.tb-actions gap'),
  controlsGap: px(decl(S, '.tb-actions #win-controls', 'margin-left'), '#win-controls margin-left'),
  iconBtnPadY: px(token(iconPad, 0), '.tb-actions .iconbtn padding'),
  iconBtnPadX: px(token(iconPad, 1), '.tb-actions .iconbtn padding'),
  winBtnW: px(decl(S, '.win-btn', 'width'), '.win-btn width'),
  winIconTop: px(token(winPad, 0), '.win-btn padding'),
  closeHoverBg: color(decl(S, '.win-btn.close:hover', 'background'), '.win-btn.close:hover background'),
  closeHoverText: color(decl(S, '.win-btn.close:hover', 'color'), '.win-btn.close:hover color'),
  fsSm: fsOf('sm'),
  fsXs: fsOf('xs'),
};

// ---------- 形ごとの違い（shapes.css・themes.css の Ledger） ----------

const SH = 'shapes.css';
const TH = 'themes.css';
// 窓枠: 帯は高く、下の線なし。パンくずは線の枠だけ（地は透明）
const frameTb = ':root[data-shape="frame"] #titlebar';
expect(SH, frameTb, 'border-bottom', '0');
expect(SH, ':root[data-shape="frame"] #cmd-crumb', 'border-color', 'var(--fr-rest)');
expect(SH, ':root[data-shape="frame"] #cmd-crumb', 'background', 'transparent');
expect(SH, ':root[data-shape="frame"] #cmd-crumb:hover', 'border-color', 'var(--accent)');
// ブロック: 下の線なし。アプリ名は強調色の札（ロゴなし・端を斜めに切る）。パンくずは面の地
expect(SH, ':root[data-shape="block"] :is(#titlebar, .topbar)', 'border-bottom', '0');
expect(SH, ':root[data-shape="block"] .tb-brand .app-logo', 'display', 'none');
expect(SH, ':root[data-shape="block"] #cmd-crumb', 'background', 'var(--blk)');
expect(SH, ':root[data-shape="block"] #cmd-crumb', 'border-color', 'transparent');
const blockTitle = ':root[data-shape="block"] .tb-brand .app-title';
expect(SH, blockTitle, 'background', 'var(--accent-fill)');
expect(SH, blockTitle, 'color', 'var(--on-accent)');
expect(SH, blockTitle, 'text-transform', 'uppercase');
const blockPad = decl(SH, blockTitle, 'padding'); // 0 10px 0 14px
const blockFont = decl(SH, blockTitle, 'font'); // 700 var(--fs-xs) "BIZ UDGothic", var(--font-ui)
const blockFontM = /^(\d+) var\(--fs-xs\) "([^"]+)"/.exec(blockFont);
if (!blockFontM) fail(`shapes.css のブロックのアプリ名の font が読めません（${blockFont}）`);
// Ledger（帳面）: 下は子持ち罫（太い罫 3px・すき間・細い罫 1px は #titlebar の下の線）。アプリ名は二重の枠の題箋
const ledgerTb = ':root[data-theme="ledger"] #titlebar';
const ledgerBg = decl(TH, ledgerTb, 'background'); // linear-gradient(var(--line), var(--line)) 0 calc(100% - 2px) / 100% 3px no-repeat, var(--bar-bg)
const ledgerBgM = /^linear-gradient\(var\(--line\), var\(--line\)\) 0 calc\(100% - (\d+)px\) \/ 100% (\d+)px no-repeat, var\(--bar-bg\)$/.exec(ledgerBg);
if (!ledgerBgM) fail(`themes.css の Ledger の #titlebar の background が読めません（${ledgerBg}）`);
const ledgerTitle = ':root[data-theme="ledger"] .tb-brand .app-title';
expect(TH, ':root[data-theme="ledger"] .tb-brand .app-logo', 'display', 'none');
expect(TH, ledgerTitle, 'border', '1px solid var(--line)');
expect(TH, ledgerTitle, 'outline', '1px solid var(--line)');
expect(TH, ledgerTitle, 'color', 'var(--text-strong)');

const looks = [
  { shape: 'frame', height: px(decl(SH, frameTb, 'flex-basis'), '窓枠 flex-basis'), rule: 'None', brand: 'Logo', crumb: 'Outline' },
  { shape: 'block', height: base.height, rule: 'None', brand: 'Label', crumb: 'Block' },
  {
    shape: 'ledger',
    height: px(decl(TH, ledgerTb, 'flex-basis'), 'Ledger flex-basis'),
    rule: 'Double',
    brand: 'Ledger',
    crumb: 'Input',
  },
];
const ledger = {
  padBottom: px(decl(TH, ledgerTb, 'padding-bottom'), 'Ledger padding-bottom'),
  ruleGap: ledgerBgM ? +ledgerBgM[1] : 0,
  ruleThick: ledgerBgM ? +ledgerBgM[2] : 0,
  brandPadL: px(decl(TH, ':root[data-theme="ledger"] .tb-brand', 'padding-left'), 'Ledger .tb-brand padding-left'),
  titleH: px(decl(TH, ledgerTitle, 'height'), 'Ledger .app-title height'),
  titlePadX: px(token(decl(TH, ledgerTitle, 'padding'), 1), 'Ledger .app-title padding'),
  outlineOffset: px(decl(TH, ledgerTitle, 'outline-offset'), 'Ledger .app-title outline-offset'),
  titleWeight: +decl(TH, ledgerTitle, 'font-weight'),
};
// 太い罫は、帯の下の余白（padding-bottom）の中に、下から すき間 の位置に描く。余白 = 太さ + すき間 でなければ描き方が合わない
if (ledgerBgM && ledger.padBottom !== ledger.ruleThick + ledger.ruleGap) {
  fail(`themes.css の Ledger の #titlebar: padding-bottom（${ledger.padBottom}px）が、太い罫（${ledger.ruleThick}px）とすき間（${ledger.ruleGap}px）の和ではありません`);
}
// 字の間（letter-spacing）は写さない。GPUI 0.2.2 の文字の書式に、字の間の指定が無いため（docs/PARITY.md に記録）
const block = {
  brandPadL: px(decl(SH, ':root[data-shape="block"] .tb-brand', 'padding-left'), 'ブロック .tb-brand padding-left'),
  titlePadL: px(token(blockPad, 3), 'ブロック .app-title padding'),
  titlePadR: px(token(blockPad, 1), 'ブロック .app-title padding'),
  titleWeight: blockFontM ? +blockFontM[1] : 0,
  titleFont: blockFontM ? blockFontM[2] : '',
};

// ---------- 左端の細い列（style.css の #rail・themes.css の Ledger の綴じ代） ----------

expect(S, '#rail', 'background', 'var(--rail-bg)');
expect(S, '#rail', 'border-right', '1px solid var(--side-line)');
expect(S, '#rail', 'justify-content', 'space-between');
expect(S, '#rail .iconbtn', 'color', 'var(--side-sub)');
expect(S, '#rail .iconbtn:hover', 'color', 'var(--side-text)');
expect(S, '#rail .iconbtn:hover', 'background', 'var(--side-hover)');
expect(S, 'body:not(.sidebar-collapsed) #btn-sidebar', 'color', 'var(--side-text)');
// 窓枠・ブロックは右の線なし（shape::outer_lines で引き分ける）
expect(SH, ':root[data-shape="frame"] #rail', 'border-right', '0');
expect(SH, ':root[data-shape="block"] :is(#sidebar, #rail)', 'border-right', '0');
const railPad = decl(S, '#rail', 'padding'); // 2px 0 8px
// ボタンの絵の大きさは index.html の data-size（開閉と設定で同じであること）
const html = readSource('index.html');
const railIcon = (id) => {
  const m = new RegExp(`id="${id}"[^>]*><i data-icon="[\\w-]+" data-size="(\\d+)"`).exec(html);
  if (!m) fail(`index.html の #${id} の絵の大きさが読めません`);
  return m ? +m[1] : 0;
};
const railIconSize = railIcon('btn-sidebar');
if (railIcon('btn-settings') !== railIconSize) fail('index.html の #btn-sidebar と #btn-settings の絵の大きさが違います');
const ledgerRail = ':root[data-theme="ledger"] #rail';
expect(TH, ledgerRail, 'align-items', 'flex-end');
expect(TH, ledgerRail, 'padding-right', '0');
// 綴じ代: 縦の糸（1px の線）と、4 か所の穴の絵（横の糸と白抜きの四角）
const ledgerRailBg = decl(TH, ledgerRail, 'background');
const holes = [...ledgerRailBg.matchAll(/var\(--toji-hole\) 0 (\d+)% \/ (\d+)px (\d+)px no-repeat/g)];
if (holes.length === 0) fail(`themes.css の Ledger の #rail の background に穴の絵がありません（${ledgerRailBg}）`);
const threadM = /linear-gradient\(var\(--line\), var\(--line\)\) (\d+)px 0 \/ 1px 100% no-repeat/.exec(ledgerRailBg);
if (!threadM) fail(`themes.css の Ledger の #rail の background に縦の糸がありません（${ledgerRailBg}）`);
const holeSvg = decodeURIComponent(decl(TH, ledgerRail, '--toji-hole'));
const holeM = /<path d='M0 ([\d.]+)H([\d.]+)' stroke='#000'\/><rect x='([\d.]+)' y='([\d.]+)' width='([\d.]+)' height='([\d.]+)' fill='#fff' stroke='#000'\/>/.exec(holeSvg);
if (!holeM) fail(`themes.css の Ledger の --toji-hole の絵が読めません（${holeSvg}）`);
if (holeM && holeM[5] !== holeM[6]) fail('Ledger の穴が正方形ではありません');
const rail = {
  width: px(decl(S, '#rail', 'width'), '#rail width'),
  padTop: px(token(railPad, 0), '#rail padding'),
  padBottom: px(token(railPad, 2), '#rail padding'),
  btnPad: px(decl(S, '#rail .iconbtn', 'padding'), '#rail .iconbtn padding'),
  icon: railIconSize,
  ledgerBtnPad: px(decl(TH, ':root[data-theme="ledger"] #rail .iconbtn', 'padding'), 'Ledger #rail .iconbtn padding'),
  threadX: threadM ? +threadM[1] : 0,
  holeAt: holes.map((h) => +h[1] / 100),
  holeW: holes.length ? +holes[0][2] : 0,
  holeH: holes.length ? +holes[0][3] : 0,
  // 線の太さは 1px。SVG の線の中心（.5）を、左上の画素の位置にする
  threadY: holeM ? +holeM[1] - 0.5 : 0,
  threadLen: holeM ? +holeM[2] : 0,
  boxX: holeM ? +holeM[3] - 0.5 : 0,
  boxSize: holeM ? +holeM[5] + 1 : 0,
};

// ---------- パレット（Ctrl+P・コマンドパレット。style.css の #cmd-input・#cmd-list・shapes.css・palette.js） ----------

const L = '#cmd-list';
const LI = '#cmd-list li';
expect(S, '#cmd-input', 'border-color', 'var(--accent)');
expect(S, L, 'background', 'var(--panel)');
expect(S, L, 'border', '1px solid var(--line)');
expect(S, L, 'border-radius', 'var(--radius-lg)');
expect(S, L, 'box-shadow', 'var(--shadow)');
expect(S, LI, 'border-radius', 'var(--radius)');
expect(S, LI, 'font-size', 'var(--fs-sm)');
expect(S, `${LI} .ico`, 'color', 'var(--sub)');
expect(S, `${LI} .lv`, 'color', 'var(--sub)');
expect(S, `${LI} .d`, 'color', 'var(--sub)');
expect(S, `${LI} .d`, 'font-size', 'var(--fs-xs)');
expect(S, `${LI}.none, ${LI}.hint`, 'color', 'var(--sub)');
expect(S, `${LI}.none, ${LI}.hint`, 'font-size', 'var(--fs-xs)');
expect(S, `${LI}.hint`, 'border-top', '1px solid var(--line)');
expect(S, 'mark', 'background', 'var(--mark-bg)');
expect(S, 'mark', 'color', 'var(--mark-text)');
const pct = (text, where) => {
  const m = /^calc\(100% \+ (\d+)px\)$/.exec(text);
  if (!m) fail(`${where}: calc(100% + Npx) として読めません（${text}）`);
  return m ? +m[1] : 0;
};
const listMax = /^min\((\d+)vh, (\d+)px\)$/.exec(decl(S, L, 'max-height'));
if (!listMax) fail(`style.css の #cmd-list の max-height が読めません`);
const onBg = /^color-mix\(in srgb, var\(--accent\) (\d+)%, transparent\)$/.exec(decl(S, `${LI}.on`, 'background'));
if (!onBg) fail('style.css の #cmd-list li.on の background が読めません');
const kbdFont = /^var\(--fs-xs\) "([^"]+)", var\(--font-ui\)$/.exec(decl(S, `${LI} kbd`, 'font'));
if (!kbdFont) fail('style.css の #cmd-list li kbd の font が読めません');
const liPad = decl(S, LI, 'padding'); // 4px 10px
const paletteJs = readSource('palette.js');
const iconSize = /\$\{icon\(c\.icon, (\d+)\)\}/.exec(paletteJs);
if (!iconSize) fail('palette.js のコマンドのアイコンの大きさが読めません');
const headIndent = /padding-left:\$\{\(h\.level - 1\) \* (\d+)\}px/.exec(paletteJs);
if (!headIndent) fail('palette.js の見出しの字下げが読めません');
// 窓枠: 入力の箱と結果の箱の線の上に名前を乗せる。結果の箱は 14px 下で、すき間はタイトルバーの色
const FR = ':root[data-shape="frame"]';
const frLabel = `${FR} #cmd:has(> #cmd-input:not([hidden]))::before, ${FR} #cmd:has(> #cmd-list:not([hidden]))::after`;
expect(SH, frLabel, 'font-size', 'var(--fs-xs)');
expect(SH, `${FR} #cmd:has(> #cmd-input:not([hidden]))::before`, 'color', 'var(--accent)');
expect(SH, `${FR} #cmd:has(> #cmd-input:not([hidden]))::before`, 'background', 'linear-gradient(var(--bar-bg) 50%, var(--input-bg) 50%)');
expect(SH, `${FR} #cmd:has(> #cmd-list:not([hidden]))::after`, 'color', 'var(--sub)');
expect(SH, `${FR} #cmd:has(> #cmd-list:not([hidden]))::after`, 'background', 'linear-gradient(var(--bar-bg) 50%, var(--panel) 50%)');
expect(SH, `${FR} #cmd-list`, 'box-shadow', `0 -${pct(decl(SH, `${FR} #cmd-list`, 'top'), '窓枠 #cmd-list top')}px 0 var(--bar-bg), var(--shadow)`);
expect(SH, `${FR} :is(#cmd-list, #ctxmenu, .ctx-sub, .tbl-picker, #findbar, #link-preview), ${FR} :is(.e-body, #help-body) .cm-tooltip.cm-tooltip-autocomplete`, 'border-color', 'var(--fr-rest)');
// ブロック: 入力欄は面の地で、左に強調色の帯。結果は線なし・角なしで入力欄に付く。選択中は強調色のベタ塗り。右端に探し方の札
const BL = ':root[data-shape="block"]';
const blockLabel = `${BL} #cmd:has(> #cmd-input:not([hidden]))::before`;
expect(SH, `${BL} #cmd-input`, 'background', 'var(--blk)');
expect(SH, `${BL} #cmd-list`, 'top', '100%');
expect(SH, `${BL} #cmd-list`, 'padding', '0');
expect(SH, `${BL} #cmd-list`, 'border', '0');
expect(SH, `${BL} #cmd-list li.on`, 'background', 'var(--accent-fill)');
expect(SH, `${BL} #cmd-list li.on`, 'color', 'var(--on-accent)');
expect(SH, `${BL} #cmd-list li.on`, 'font-weight', '700');
expect(SH, `${BL} #cmd-list li.hint`, 'background', 'var(--blk)');
expect(SH, blockLabel, 'background', 'var(--bar-bg)');
expect(SH, blockLabel, 'font', '700 var(--fs-xs) "BIZ UDGothic", var(--font-ui)');
const blockBar = /^inset (\d+)px 0 0 var\(--accent\)$/.exec(decl(SH, `${BL} #cmd-input`, 'box-shadow'));
if (!blockBar) fail('shapes.css のブロックの #cmd-input の box-shadow が読めません');
const blockLabelPad = /^0 (\d+)px 0 calc\(var\(--cut\) \+ (\d+)px\)$/.exec(decl(SH, blockLabel, 'padding'));
if (!blockLabelPad) fail('shapes.css のブロックの探し方の札の padding が読めません');
const blockInputPad = /^calc\(([\d.]+) \* var\(--fs-xs\) \+ var\(--cut\) \+ (\d+)px\)$/.exec(decl(SH, `${BL} #cmd:has(> #cmd-input:not([hidden])) #cmd-input`, 'padding-right'));
if (!blockInputPad) fail('shapes.css のブロックの入力欄の padding-right が読めません');
// 探し方の札の色: テーマの色を、いちばん濃い文字の色へ寄せる（memo は --syn-func、cmd は --warn、head は --accent）
const kindMix = (name, src) => {
  const m = new RegExp(`^color-mix\\(in srgb, var\\(--${src}\\) (\\d+)%, var\\(--text-strong\\)\\)$`).exec(decl(SH, BL, `--kind-${name}`));
  if (!m) fail(`shapes.css の --kind-${name} が読めません`);
  return m ? +m[1] : 0;
};
const kindPct = kindMix('memo', 'syn-func');
if (kindMix('cmd', 'warn') !== kindPct || kindMix('head', 'accent') !== kindPct) fail('shapes.css の --kind-* の割合がそろっていません');
const blockLiPad = decl(SH, `${BL} #cmd-list li`, 'padding'); // 5px 12px
const palette = {
  inputPadX: px(token(decl(S, '#cmd-input', 'padding'), 1), '#cmd-input padding'),
  listGap: pct(decl(S, L, 'top'), '#cmd-list top'),
  listPad: px(decl(S, L, 'padding'), '#cmd-list padding'),
  listMaxVh: listMax ? +listMax[1] / 100 : 0,
  listMaxH: listMax ? +listMax[2] : 0,
  rowGap: px(decl(S, LI, 'gap'), '#cmd-list li gap'),
  rowPadY: px(token(liPad, 0), '#cmd-list li padding'),
  rowPadX: px(token(liPad, 1), '#cmd-list li padding'),
  onTint: onBg ? +onBg[1] : 0,
  icon: iconSize ? +iconSize[1] : 0,
  lvW: px(decl(S, `${LI} .lv`, 'width'), '#cmd-list li .lv width'),
  headIndent: headIndent ? +headIndent[1] : 0,
  kbdGap: px(decl(S, `${LI} .d + kbd`, 'margin-left'), '#cmd-list li .d + kbd margin-left'),
  kbdFont: kbdFont ? kbdFont[1] : '',
  hintTop: px(decl(S, `${LI}.hint`, 'margin-top'), '#cmd-list li.hint margin-top'),
  frameDrop: px(decl(SH, `${FR} #cmd:has(> #cmd-input:not([hidden]))`, 'top'), '窓枠 #cmd top'),
  frameGap: pct(decl(SH, `${FR} #cmd-list`, 'top'), '窓枠 #cmd-list top'),
  framePadTop: px(token(decl(SH, `${FR} #cmd-list`, 'padding'), 0), '窓枠 #cmd-list padding'),
  frameLabelLeft: px(decl(SH, frLabel, 'left'), '窓枠 パレットの名前 left'),
  frameLabelPadX: px(token(decl(SH, frLabel, 'padding'), 1), '窓枠 パレットの名前 padding'),
  frameLabelH: px(decl(SH, frLabel, 'line-height'), '窓枠 パレットの名前 line-height'),
  blockBar: blockBar ? +blockBar[1] : 0,
  blockRowPadY: px(token(blockLiPad, 0), 'ブロック #cmd-list li padding'),
  blockRowPadX: px(token(blockLiPad, 1), 'ブロック #cmd-list li padding'),
  kindPadR: blockLabelPad ? +blockLabelPad[1] : 0,
  kindPadCut: blockLabelPad ? +blockLabelPad[2] : 0,
  kindInputFs: blockInputPad ? +blockInputPad[1] : 0,
  kindInputExtra: blockInputPad ? +blockInputPad[2] : 0,
  kindPct,
};

// ---------- お知らせ（style.css の #toast。画面の下の中央に重ねる） ----------

const T = '#toast .toast-item';
expect(S, T, 'background', 'var(--toast-bg)');
expect(S, T, 'border', '1px solid var(--accent)');
expect(S, T, 'border-radius', 'var(--radius-lg)');
expect(S, T, 'font-size', 'var(--fs-sm)');
expect(S, T, 'box-shadow', 'var(--shadow)');
expect(S, '#toast', 'color', 'var(--toast-text)');
expect(S, `${T}.error`, 'border-color', 'var(--danger)');
expect(S, '#toast .toast-action', 'border-color', 'var(--accent)');
const toastInset = /^auto auto (\d+)px 50%$/.exec(decl(S, '#toast', 'inset'));
if (!toastInset) fail('style.css の #toast の inset が読めません');
const toastMax = /^min\((\d+)px, (\d+)vw\)$/.exec(decl(S, T, 'max-width'));
if (!toastMax) fail('style.css の #toast .toast-item の max-width が読めません');
const toastPad = decl(S, T, 'padding'); // 8px 16px
const actionPad = decl(S, '#toast .toast-action', 'padding'); // 2px 10px
const toast = {
  bottom: toastInset ? +toastInset[1] : 0,
  stackGap: px(decl(S, '#toast', 'gap'), '#toast gap'),
  maxW: toastMax ? +toastMax[1] : 0,
  maxVw: toastMax ? +toastMax[2] / 100 : 0,
  padY: px(token(toastPad, 0), '#toast .toast-item padding'),
  padX: px(token(toastPad, 1), '#toast .toast-item padding'),
  gap: px(decl(S, T, 'gap'), '#toast .toast-item gap'),
  actionPadY: px(token(actionPad, 0), '#toast .toast-action padding'),
  actionPadX: px(token(actionPad, 1), '#toast .toast-action padding'),
  closeMr: -px(decl(S, '#toast .toast-close', 'margin-right'), '#toast .toast-close margin-right'),
  iconBtnPadY: px(token(decl(S, '.iconbtn', 'padding'), 0), '.iconbtn padding'),
  iconBtnPadX: px(token(decl(S, '.iconbtn', 'padding'), 1), '.iconbtn padding'),
};

// ---------- ロゴ（jade.svg。線のアイコンは gen-themes.mjs が icons.js から作る） ----------

const logo = readSource('jade.svg')
  .replace(/<!--[\s\S]*?-->/g, '')
  .replace(/\s*\n\s*/g, ' ')
  .trim();

if (errors.length > 0) {
  for (const e of errors) console.error(`エラー: ${e}`);
  process.exit(1);
}

// ---------- Rust の書き出し（rustfmt を通した後と同じ形） ----------

const f32 = (n) => (Number.isInteger(n) ? `${n}.0` : String(n));
const hex = (c) => '0x' + c.toString(16).padStart(8, '0');
const q = (s) => '"' + String(s).replace(/\\/g, '\\\\').replace(/"/g, '\\"') + '"';

function emit() {
  const o = [];
  const c = (doc, decl) => {
    o.push(`/// ${doc}`);
    o.push(decl);
  };
  o.push('//! 生成: tools/gen-titlebar.mjs（出典: Electron 版の style.css・shapes.css・themes.css のタイトルバーの規則と、jade.svg）。手で書き換えない');
  o.push('');
  c('左右の列の最小の幅（grid-template-columns。中央の欄を窓の真ん中に置く）', `pub const SIDE_MIN: f32 = ${f32(base.sideMin)};`);
  c('中央の欄（パンくず）の最大の幅', `pub const CENTER_MAX: f32 = ${f32(base.centerMax)};`);
  c('アプリ名の左右の余白（.tb-brand）', `pub const BRAND_PAD_X: f32 = ${f32(base.brandPadX)};`);
  c('ロゴの大きさと、右のすき間', `pub const LOGO: f32 = ${f32(base.logo)};`);
  o.push(`pub const LOGO_GAP: f32 = ${f32(base.logoGap)};`);
  c('アプリ名の太さ', `pub const TITLE_WEIGHT: f32 = ${f32(base.titleWeight)};`);
  c('パンくずの高さ・左右の余白・中のすき間・キーの説明の左のすき間', `pub const CRUMB_H: f32 = ${f32(base.crumbH)};`);
  o.push(`pub const CRUMB_PAD_X: f32 = ${f32(base.crumbPadX)};`);
  o.push(`pub const CRUMB_GAP: f32 = ${f32(base.crumbGap)};`);
  o.push(`pub const KBD_GAP: f32 = ${f32(base.kbdGap)};`);
  c('右の列のボタンのすき間と、窓の操作ボタンの左のすき間', `pub const ACTIONS_GAP: f32 = ${f32(base.actionsGap)};`);
  o.push(`pub const CONTROLS_GAP: f32 = ${f32(base.controlsGap)};`);
  c('右の列の絵のボタン（.tb-actions .iconbtn）の上下・左右の余白', `pub const ICON_BTN_PAD_Y: f32 = ${f32(base.iconBtnPadY)};`);
  o.push(`pub const ICON_BTN_PAD_X: f32 = ${f32(base.iconBtnPadX)};`);
  c('窓の操作ボタンの幅と、絵の上の余白（絵は 24px の枠）', `pub const WIN_BTN_W: f32 = ${f32(base.winBtnW)};`);
  o.push(`pub const WIN_ICON_TOP: f32 = ${f32(base.winIconTop)};`);
  c('閉じるボタンに乗ったときの地と絵の色（Windows 11 と同じ。テーマによらない）', `pub const CLOSE_HOVER_BG: u32 = ${hex(base.closeHoverBg)};`);
  o.push(`pub const CLOSE_HOVER_TEXT: u32 = ${hex(base.closeHoverText)};`);
  c('--fs-sm・--fs-xs: max(最小, 画面の文字サイズ − 差)', `pub const FS_SM: (f32, f32) = (${f32(base.fsSm[0])}, ${f32(base.fsSm[1])});`);
  o.push(`pub const FS_XS: (f32, f32) = (${f32(base.fsXs[0])}, ${f32(base.fsXs[1])});`);
  o.push('');
  o.push('/// 帯の下の区切り（標準の 1px の線は、どの形も使わない）');
  o.push('#[derive(Clone, Copy, PartialEq, Eq, Debug)]');
  o.push('pub enum Rule {');
  o.push('    /// なし');
  o.push('    None,');
  o.push('    /// 子持ち罫（太い罫・すき間・細い罫 1px）');
  o.push('    Double,');
  o.push('}');
  o.push('');
  o.push('/// アプリ名の出し方');
  o.push('#[derive(Clone, Copy, PartialEq, Eq, Debug)]');
  o.push('pub enum Brand {');
  o.push('    /// ロゴと名前');
  o.push('    Logo,');
  o.push('    /// 強調色の札（大文字・端を斜めに切る）');
  o.push('    Label,');
  o.push('    /// 二重の枠の題箋');
  o.push('    Ledger,');
  o.push('}');
  o.push('');
  o.push('/// パンくずの面');
  o.push('#[derive(Clone, Copy, PartialEq, Eq, Debug)]');
  o.push('pub enum Crumb {');
  o.push('    /// 入力欄の地（--input-bg）と 1px の線（--line）');
  o.push('    Input,');
  o.push('    /// 地は透明で、線（--fr-rest）だけ');
  o.push('    Outline,');
  o.push('    /// 面の地（--blk）。線なし');
  o.push('    Block,');
  o.push('}');
  o.push('');
  o.push('/// 形ごとの違い（SHAPES の形ごとに 1 つ）');
  o.push('pub struct Look {');
  o.push("    pub shape: &'static str,");
  o.push('    pub height: f32,');
  // 下の罫（帳面の子持ち罫）とアプリ名の出し方は、アプリバーを無くした形では読まない（出典の表として残す）
  o.push('    #[allow(dead_code)]');
  o.push('    pub rule: Rule,');
  o.push('    #[allow(dead_code)]');
  o.push('    pub brand: Brand,');
  o.push('    pub crumb: Crumb,');
  o.push('}');
  o.push('');
  o.push(`pub const LOOKS: [Look; ${looks.length}] = [`);
  for (const l of looks) {
    o.push('    Look {');
    o.push(`        shape: ${q(l.shape)},`);
    o.push(`        height: ${f32(l.height)},`);
    o.push(`        rule: Rule::${l.rule},`);
    o.push(`        brand: Brand::${l.brand},`);
    o.push(`        crumb: Crumb::${l.crumb},`);
    o.push('    },');
  }
  o.push('];');
  o.push('');
  c('ブロック: アプリ名の札（.tb-brand の左の余白・札の左右の余白・太さ・書体）', `pub const BLOCK_BRAND_PAD_L: f32 = ${f32(block.brandPadL)};`);
  o.push(`pub const BLOCK_TITLE_PAD_L: f32 = ${f32(block.titlePadL)};`);
  o.push(`pub const BLOCK_TITLE_PAD_R: f32 = ${f32(block.titlePadR)};`);
  o.push(`pub const BLOCK_TITLE_WEIGHT: f32 = ${f32(block.titleWeight)};`);
  o.push(`pub const BLOCK_TITLE_FONT: &str = ${q(block.titleFont)};`);
  c('Ledger: 太い罫の太さとすき間（合わせて帯の下の余白）・題箋の左の余白・高さ・左右の余白・外の枠までの間・太さ', `pub const LEDGER_RULE_THICK: f32 = ${f32(ledger.ruleThick)};`);
  o.push(`pub const LEDGER_RULE_GAP: f32 = ${f32(ledger.ruleGap)};`);
  o.push(`pub const LEDGER_BRAND_PAD_L: f32 = ${f32(ledger.brandPadL)};`);
  o.push(`pub const LEDGER_TITLE_H: f32 = ${f32(ledger.titleH)};`);
  o.push(`pub const LEDGER_TITLE_PAD_X: f32 = ${f32(ledger.titlePadX)};`);
  o.push(`pub const LEDGER_OUTLINE_OFFSET: f32 = ${f32(ledger.outlineOffset)};`);
  o.push(`pub const LEDGER_TITLE_WEIGHT: f32 = ${f32(ledger.titleWeight)};`);
  o.push('');
  c('左端の細い列（#rail）の幅・上下の余白・ボタンの余白・絵の大きさ', `pub const RAIL_W: f32 = ${f32(rail.width)};`);
  o.push(`pub const RAIL_PAD_TOP: f32 = ${f32(rail.padTop)};`);
  o.push(`pub const RAIL_PAD_BOTTOM: f32 = ${f32(rail.padBottom)};`);
  o.push(`pub const RAIL_BTN_PAD: f32 = ${f32(rail.btnPad)};`);
  o.push(`pub const RAIL_ICON: f32 = ${f32(rail.icon)};`);
  c('Ledger の綴じ代: ボタンの余白・縦の糸の位置・穴の縦の位置（帯の高さから穴の高さを引いた分の割合）・穴の絵の寸法', `pub const LEDGER_RAIL_BTN_PAD: f32 = ${f32(rail.ledgerBtnPad)};`);
  o.push(`pub const LEDGER_THREAD_X: f32 = ${f32(rail.threadX)};`);
  o.push(`pub const LEDGER_HOLE_AT: [f32; ${rail.holeAt.length}] = [${rail.holeAt.map(f32).join(', ')}];`);
  o.push(`pub const LEDGER_HOLE_W: f32 = ${f32(rail.holeW)};`);
  o.push(`pub const LEDGER_HOLE_H: f32 = ${f32(rail.holeH)};`);
  o.push(`pub const LEDGER_HOLE_THREAD_Y: f32 = ${f32(rail.threadY)};`);
  o.push(`pub const LEDGER_HOLE_THREAD_LEN: f32 = ${f32(rail.threadLen)};`);
  o.push(`pub const LEDGER_HOLE_BOX_X: f32 = ${f32(rail.boxX)};`);
  o.push(`pub const LEDGER_HOLE_BOX: f32 = ${f32(rail.boxSize)};`);
  o.push('');
  c('パレット: 入力欄の左右の余白', `pub const CMD_INPUT_PAD_X: f32 = ${f32(palette.inputPadX)};`);
  c('パレット: 結果の箱の入力欄からの間・内の余白・最大の高さ（窓の高さの割合と px の小さい方）', `pub const CMD_LIST_GAP: f32 = ${f32(palette.listGap)};`);
  o.push(`pub const CMD_LIST_PAD: f32 = ${f32(palette.listPad)};`);
  o.push(`pub const CMD_LIST_MAX_VH: f32 = ${f32(palette.listMaxVh)};`);
  o.push(`pub const CMD_LIST_MAX_H: f32 = ${f32(palette.listMaxH)};`);
  c('パレット: 候補の行のすき間・上下と左右の余白・選択中の地（強調色の %）・アイコンの大きさ', `pub const CMD_ROW_GAP: f32 = ${f32(palette.rowGap)};`);
  o.push(`pub const CMD_ROW_PAD_Y: f32 = ${f32(palette.rowPadY)};`);
  o.push(`pub const CMD_ROW_PAD_X: f32 = ${f32(palette.rowPadX)};`);
  o.push(`pub const CMD_ON_TINT: f32 = ${f32(palette.onTint)};`);
  o.push(`pub const CMD_ICON: f32 = ${f32(palette.icon)};`);
  c('パレット: 見出しの階層（H1〜H6）の幅・階層ごとの字下げ・キーの左のすき間・キーの書体・案内の行の上の間', `pub const CMD_LV_W: f32 = ${f32(palette.lvW)};`);
  o.push(`pub const CMD_HEAD_INDENT: f32 = ${f32(palette.headIndent)};`);
  o.push(`pub const CMD_KBD_GAP: f32 = ${f32(palette.kbdGap)};`);
  o.push(`pub const CMD_KBD_FONT: &str = ${q(palette.kbdFont)};`);
  o.push(`pub const CMD_HINT_TOP: f32 = ${f32(palette.hintTop)};`);
  c('窓枠のパレット: 開いている間の入力欄の下げ幅・結果の箱の間（すき間はタイトルバーの色）・結果の箱の上の余白・線の上の名前の位置と余白と高さ', `pub const FRAME_CMD_DROP: f32 = ${f32(palette.frameDrop)};`);
  o.push(`pub const FRAME_CMD_LIST_GAP: f32 = ${f32(palette.frameGap)};`);
  o.push(`pub const FRAME_CMD_LIST_PAD_TOP: f32 = ${f32(palette.framePadTop)};`);
  o.push(`pub const FRAME_CMD_LABEL_LEFT: f32 = ${f32(palette.frameLabelLeft)};`);
  o.push(`pub const FRAME_CMD_LABEL_PAD_X: f32 = ${f32(palette.frameLabelPadX)};`);
  o.push(`pub const FRAME_CMD_LABEL_H: f32 = ${f32(palette.frameLabelH)};`);
  c('ブロックのパレット: 入力欄の左の強調色の帯・候補の行の余白・探し方の札の右の余白と切り口の右の余白・入力欄の右の余白（fs_xs の倍数と足す px）・札の色の割合（%）', `pub const BLOCK_CMD_BAR: f32 = ${f32(palette.blockBar)};`);
  o.push(`pub const BLOCK_CMD_ROW_PAD_Y: f32 = ${f32(palette.blockRowPadY)};`);
  o.push(`pub const BLOCK_CMD_ROW_PAD_X: f32 = ${f32(palette.blockRowPadX)};`);
  o.push(`pub const BLOCK_CMD_KIND_PAD_R: f32 = ${f32(palette.kindPadR)};`);
  o.push(`pub const BLOCK_CMD_KIND_PAD_CUT: f32 = ${f32(palette.kindPadCut)};`);
  o.push(`pub const BLOCK_CMD_INPUT_FS: f32 = ${f32(palette.kindInputFs)};`);
  o.push(`pub const BLOCK_CMD_INPUT_EXTRA: f32 = ${f32(palette.kindInputExtra)};`);
  o.push(`pub const BLOCK_CMD_KIND_MIX: f32 = ${f32(palette.kindPct)};`);
  o.push('');
  c('お知らせ（#toast）: 下からの位置・重ねる間・最大の幅（px と窓の幅の割合の小さい方）・上下と左右の余白・中のすき間', `pub const TOAST_BOTTOM: f32 = ${f32(toast.bottom)};`);
  o.push(`pub const TOAST_STACK_GAP: f32 = ${f32(toast.stackGap)};`);
  o.push(`pub const TOAST_MAX_W: f32 = ${f32(toast.maxW)};`);
  o.push(`pub const TOAST_MAX_VW: f32 = ${f32(toast.maxVw)};`);
  o.push(`pub const TOAST_PAD_Y: f32 = ${f32(toast.padY)};`);
  o.push(`pub const TOAST_PAD_X: f32 = ${f32(toast.padX)};`);
  o.push(`pub const TOAST_GAP: f32 = ${f32(toast.gap)};`);
  c('お知らせのボタン（元に戻す）の余白と、閉じるボタンを右へ寄せる幅', `pub const TOAST_ACTION_PAD_Y: f32 = ${f32(toast.actionPadY)};`);
  o.push(`pub const TOAST_ACTION_PAD_X: f32 = ${f32(toast.actionPadX)};`);
  o.push(`pub const TOAST_CLOSE_PULL: f32 = ${f32(toast.closeMr)};`);
  c('絵だけのボタン（.iconbtn。お知らせの閉じる）の上下・左右の余白', `pub const ICONBTN_PAD_Y: f32 = ${f32(toast.iconBtnPadY)};`);
  o.push(`pub const ICONBTN_PAD_X: f32 = ${f32(toast.iconBtnPadX)};`);
  o.push('');
  o.push('/// アプリのロゴ（jade.svg。コメントを除いたもの）');
  o.push(`pub const LOGO_SVG: &str = ${q(logo)};`);
  // アプリバーを無くした形（2026-12-02。docs/PARITY.md）で使わなくなった値は、Electron 版の出典の表として残し、項目ごとに
  //   使わないことを許す（モジュールごとに許すと、使うはずの値を使い忘れても気づかない。束 A のレビュー）
  return (
    o
      .flatMap((line) => {
        const name = /^pub (?:const|static) ([A-Z0-9_]+)/.exec(line)?.[1];
        return name && SOURCE_ONLY.has(name) ? ['#[allow(dead_code)] // アプリバーを無くした形では使わない（出典の表として残す）', line] : [line];
      })
      .join('\n') + '\n'
  );
}

// アプリバー・左端の列にだけ使っていた値（ロゴ・題箋・パンくずの余白・右の列・左端の列・帳面の綴じ代）
const SOURCE_ONLY = new Set(
  (
    'SIDE_MIN BRAND_PAD_X LOGO LOGO_GAP TITLE_WEIGHT CRUMB_PAD_X ACTIONS_GAP CONTROLS_GAP ICON_BTN_PAD_Y ICON_BTN_PAD_X FS_SM FS_XS ' +
    'BLOCK_BRAND_PAD_L BLOCK_TITLE_PAD_L BLOCK_TITLE_PAD_R LEDGER_RULE_THICK LEDGER_RULE_GAP LEDGER_BRAND_PAD_L LEDGER_TITLE_H ' +
    'LEDGER_TITLE_PAD_X LEDGER_OUTLINE_OFFSET LEDGER_TITLE_WEIGHT RAIL_W RAIL_PAD_TOP RAIL_PAD_BOTTOM RAIL_BTN_PAD RAIL_ICON ' +
    'LEDGER_RAIL_BTN_PAD LEDGER_THREAD_X LEDGER_HOLE_AT LEDGER_HOLE_W LEDGER_HOLE_H LEDGER_HOLE_THREAD_Y LEDGER_HOLE_THREAD_LEN ' +
    'LEDGER_HOLE_BOX_X LEDGER_HOLE_BOX'
  ).split(' '),
);

const text = emit();
if (check) {
  const now = existsSync(outPath) ? readFileSync(outPath, 'utf8').replace(/\r\n/g, '\n') : null;
  if (now !== text) {
    console.error(`${outPath} が、出典から作った表と違います。node tools/gen-titlebar.mjs で作り直してください`);
    process.exit(1);
  }
  console.log('タイトルバーの表は出典と一致しています');
} else {
  writeFileSync(outPath, text, 'utf8');
  console.log(`titlebar_gen.rs を書きました（形 ${looks.length}）`);
}
