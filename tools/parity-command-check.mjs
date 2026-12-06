// Electron 版 Jade のキー・項目の名前・設定の項目名を抜き出し、jade-gpui にあるかを調べる。
//   key   : help.md のキーの表・JS の key: '…'（パレット・書式・CodeMirror のキー割り当て）・JS のコメントの「Ctrl+…」・
//           keydown の処理の e.altKey && e.key === 'c'・index.html のボタンの説明の（Alt+C）
//           → jade-gpui の KeyBinding::new / shifted_symbol_key の割り当て
//   label : JS の label: '…'（コマンドパレット・右クリックのメニュー・書式・スラッシュ・設定の項目名など）
//           → jade-gpui の .rs の文字列リテラル（同じ文字列があれば「ある」）
//   pref  : prefs.js の BASE_DEFAULTS と ITEMS の key → jade-gpui の .rs の文字列リテラル
// 名前が違う同じ機能・機能でないもの・分かっている劣化は docs/parity-commands.tsv に書く。
//   列: kind / electron（下の出力の名前のまま）/ gpui（jade-gpui 側の名前。− は対象外、未 は分かっている劣化）/ メモ
//   gpui の欄は「 | 」で区切って複数書ける。"…" と書くと、キーでも文字列リテラルで探す
// 表に無い項目、表の gpui 側の名前が jade-gpui に無い行、Electron 版から消えた行があれば、終了コードを 1 にする。
//
// 使い方: node tools/parity-command-check.mjs [--jade <Electron 版の場所>] [--gpui <jade-rs の場所>] [--table <対応表>] [--known]
//   --known: 表で「未」にした項目（分かっている劣化）も出す
import { readFileSync, readdirSync, statSync } from 'node:fs';
import { join, relative, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const args = process.argv.slice(2);
const argOf = (name) => (args.includes(name) ? args[args.indexOf(name) + 1] : undefined);
const jadeDir = argOf('--jade') ?? process.env.JADE_DIR ?? 'C:\\projects\\Jade';
const showKnown = args.includes('--known');
const gpuiRoot = argOf('--gpui') ?? root; // jade-gpui の .rs を読む場所（テストで差し替える）
const gpuiSrc = join(gpuiRoot, 'apps', 'jade-gpui', 'src');
const tablePath = argOf('--table') ?? join(root, 'docs', 'parity-commands.tsv');

function walk(dir, ext, skip = []) {
  const out = [];
  for (const name of readdirSync(dir)) {
    const p = join(dir, name);
    if (skip.includes(name)) continue;
    if (statSync(p).isDirectory()) out.push(...walk(p, ext, skip));
    else if (p.endsWith(ext)) out.push(p);
  }
  return out;
}
const lineOf = (text, index) => text.slice(0, index).split('\n').length;

// ---------- キーの名前をそろえる（Ctrl → Shift → Alt → キー。キーは大文字・矢印は記号） ----------
const KEY_NAMES = {
  arrowleft: '←', left: '←', arrowright: '→', right: '→', arrowup: '↑', up: '↑', arrowdown: '↓', down: '↓',
  escape: 'Esc', esc: 'Esc', enter: 'Enter', return: 'Enter', tab: 'Tab', space: 'Space', backspace: 'Backspace',
  delete: 'Delete', del: 'Delete', home: 'Home', end: 'End', pageup: 'PageUp', pagedown: 'PageDown',
  '¥': '\\', plus: '+', minus: '-',
};
const MODS = { ctrl: 'Ctrl', mod: 'Ctrl', control: 'Ctrl', commandorcontrol: 'Ctrl', shift: 'Shift', alt: 'Alt' };
const MOD_ORDER = ['Ctrl', 'Shift', 'Alt'];
function normKey(parts) {
  const mods = new Set();
  let key = '';
  for (const raw of parts) {
    const p = raw.trim();
    if (MODS[p.toLowerCase()]) mods.add(MODS[p.toLowerCase()]);
    else key = KEY_NAMES[p.toLowerCase()] ?? (p.length === 1 ? p.toUpperCase() : p[0].toUpperCase() + p.slice(1));
  }
  if (!key) return null;
  return [...MOD_ORDER.filter((m) => mods.has(m)), key].join('+');
}
// 「Ctrl+Shift+F」「Mod-Shift-l」の形。区切り自体がキーのとき（Ctrl++・Ctrl+-）も読む
function splitCombo(s, sep) {
  const parts = [];
  let cur = '';
  for (let i = 0; i < s.length; i++) {
    if (s[i] === sep && cur !== '') parts.push(cur), (cur = '');
    else cur += s[i];
  }
  if (cur !== '') parts.push(cur);
  return parts;
}
const MOUSE = /クリック|ホイール|ドラッグ|乗せ|click|wheel|drag/i;
// 「Ctrl+Alt+← / →」「Ctrl+1〜8」「Ctrl+P → @」をばらす（後ろの片方は前の修飾キーを引き継ぐ）
function keysOfText(text) {
  if (MOUSE.test(text)) return [];
  const out = [];
  let prefix = [];
  // 「Ctrl+Alt+↑↓」は ↑ と ↓ の 2 つ
  const spread = text.replace(/([←→↑↓])(?=[←→↑↓])/g, '$1 / ');
  for (const piece of spread.split(/\s*\/\s*|\s*〜\s*|\s+→\s+/)) {
    if (!piece) continue;
    const sep = /^(Mod|Ctrl|Shift|Alt)-/i.test(piece) ? '-' : '+';
    const parts = splitCombo(piece, sep);
    const mods = parts.filter((p) => MODS[p.toLowerCase()]);
    if (mods.length) prefix = parts.slice(0, -1);
    else if (parts.length === 1 && prefix.length && /^[←→↑↓0-9\]\[]$/.test(parts[0])) parts.unshift(...prefix);
    else if (!/^F\d{1,2}$/i.test(piece) && !/^(Shift-)?(Tab|Enter|Escape|Esc)$/i.test(piece)) continue;
    const k = normKey(parts);
    if (k) out.push(k);
  }
  return out;
}

// ---------- Electron 版から抜き出す ----------
const items = new Map(); // `${kind}\t${name}` → { kind, name, at: [出典] }
function add(kind, name, at) {
  const id = `${kind}\t${name}`;
  if (!items.has(id)) items.set(id, { kind, name, at: [] });
  items.get(id).at.push(at);
}
const unescapeJs = (s) => s.replace(/\\(.)/g, '$1');

const jsFiles = walk(join(jadeDir, 'renderer'), '.js', ['vendor', 'node_modules']).concat(walk(join(jadeDir, 'main'), '.js'), [join(jadeDir, 'main.js')]);
const STR = String.raw`(?:'((?:[^'\\\n]|\\.)*)'|\x60((?:[^\x60\\]|\\.)*)\x60)`;
for (const file of jsFiles) {
  const text = readFileSync(file, 'utf8');
  const rel = relative(jadeDir, file).replaceAll('\\', '/');
  // label: 'a' / label: cond ? 'a' : 'b' / label: `テーマ: ${t.name}`
  const labelRe = new RegExp(String.raw`\blabel:\s*((?:[^,'\x60{}\n]*?\?\s*)?)${STR}(?:\s*:\s*${STR})?`, 'g');
  for (const m of text.matchAll(labelRe)) {
    const at = `${rel}:${lineOf(text, m.index)}`;
    for (const v of [m[2] ?? m[3], m[4] ?? m[5]]) {
      if (v === undefined) continue;
      const name = unescapeJs(v).replace(/\$\{[^}]*\}/g, '{}');
      if (/[ぁ-んァ-ヶ一-龠ａ-ｚＡ-Ｚ]/.test(name)) add('label', name, at);
    }
  }
  // key: 'Ctrl+B' / key: 'Mod-Shift-l'
  for (const m of text.matchAll(/\bkey:\s*'((?:[^'\\]|\\.)*)'/g)) {
    for (const k of keysOfText(unescapeJs(m[1]))) add('key', k, `${rel}:${lineOf(text, m.index)}`);
  }
  // keydown の処理の「e.altKey && e.key.toLowerCase() === 'c'」（コメントに書いていないキーを拾う）
  for (const m of text.matchAll(/^(?=.*\be\.(?:ctrlKey|altKey)\b).*\be\.key(?:\.toLowerCase\(\))?\s*===\s*'([^']{1,10})'.*$/gm)) {
    const line = m[0];
    const mods = ['ctrl', 'shift', 'alt'].filter((k) => new RegExp(String.raw`(?<!!)\be\.${k}Key\b`).test(line));
    const k = normKey([...mods, m[1]]);
    if (k && mods.length) add('key', k, `${rel}:${lineOf(text, m.index)}`);
  }
  // コメントの中の「Ctrl+…」「Alt+…」「Shift+…」「F1」など
  for (const m of text.matchAll(/\/\/[^\n]*|\/\*[\s\S]*?\*\//g)) {
    for (const t of m[0].matchAll(/(?<![A-Za-z])(?:(?:Ctrl|Alt|Shift|Mod)\+)+(?:[A-Za-z0-9]+|[←→↑↓;=\-\\¥,.[\]/]|\+)(?:\s*\/\s*[←→↑↓](?![A-Za-z]))?|(?<![A-Za-z0-9])F(?:[1-9]|1[0-2])(?![0-9A-Za-z])/g)) {
      const rest = m[0].slice(t.index + t[0].length, t.index + t[0].length + 6);
      if (MOUSE.test(rest)) continue;
      for (const k of keysOfText(t[0])) add('key', k, `${rel}:${lineOf(text, m.index + t.index)}`);
    }
  }
}
// help.md のキーの表（行の先頭の欄の `…`）
{
  const file = join(jadeDir, 'renderer', 'help.md');
  const lines = readFileSync(file, 'utf8').split('\n');
  lines.forEach((line, i) => {
    const first = /^\|([^|]*(?:\\\|[^|]*)*)\|/.exec(line);
    if (!first) return;
    for (const m of first[1].matchAll(/`([^`]+)`/g)) {
      for (const k of keysOfText(m[1])) add('key', k, `renderer/help.md:${i + 1}`);
    }
  });
}
// 本文の編集欄（CodeMirror）の既定のキー割り当て。Electron 版の mdeditor.js が defaultKeymap・historyKeymap を入れているので、
// Electron 版のソースに書いていなくても効く（PageUp・PageDown・Ctrl+[ など）。Windows のキー（key と shift）だけを見る
{
  const file = join(jadeDir, 'node_modules', '@codemirror', 'commands', 'dist', 'index.js');
  const text = readFileSync(file, 'utf8');
  for (const name of ['historyKeymap', 'standardKeymap', 'defaultKeymap']) {
    const start = text.indexOf(`const ${name} =`);
    if (start < 0) throw new Error(`@codemirror/commands に ${name} がありません`);
    const block = text.slice(start, text.indexOf('];', start));
    for (const m of block.matchAll(/\{\s*key:\s*"([^"]+)"([^}]*)\}/g)) {
      const at = `node_modules/@codemirror/commands:${lineOf(text, start + m.index)}`;
      const combo = m[1].replace(/\\\\/g, '\\'); // JS の文字列の「\\」は 1 文字の \
      const k = normKey(splitCombo(combo, '-'));
      if (k) add('key', k, at);
      if (/\bshift:/.test(m[2])) {
        const ks = normKey(splitCombo(`Shift-${combo}`, '-'));
        if (ks) add('key', ks, at);
      }
    }
  }
}
// index.html のボタンの説明（title="…（Alt+C）"）のキー
{
  const file = join(jadeDir, 'renderer', 'index.html');
  const text = readFileSync(file, 'utf8');
  for (const m of text.matchAll(/title="([^"]*)"/g)) {
    for (const p of m[1].matchAll(/[(（]([^()（）]*)[)）]/g)) {
      for (const k of keysOfText(p[1])) add('key', k, `renderer/index.html:${lineOf(text, m.index)}`);
    }
  }
}
// 設定の項目名（prefs.js の BASE_DEFAULTS と ITEMS）
{
  const file = join(jadeDir, 'renderer', 'prefs.js');
  const text = readFileSync(file, 'utf8');
  const base = /const BASE_DEFAULTS = \{([^\n]*)\};/.exec(text);
  if (!base) throw new Error('prefs.js に BASE_DEFAULTS がありません');
  for (const m of base[1].matchAll(/(?:^|,\s*)([A-Za-z]+):/g)) add('pref', m[1], `renderer/prefs.js:${lineOf(text, base.index)}`);
  for (const m of text.matchAll(/^\s*\{ key: '([A-Za-z]+)', pane:/gm)) add('pref', m[1], `renderer/prefs.js:${lineOf(text, m.index)}`);
}
// 拡張機能の設定の項目名（extensions/*/index.js の prefs の key）
for (const file of walk(join(jadeDir, 'renderer', 'extensions'), '.js')) {
  const text = readFileSync(file, 'utf8');
  for (const m of text.matchAll(/\bkey:\s*'([a-z][A-Za-z]+)',\s*(?:pane|type|group):/g)) {
    add('pref', m[1], `${relative(jadeDir, file).replaceAll('\\', '/')}:${lineOf(text, m.index)}`);
  }
}

// ---------- jade-gpui 側 ----------
const rsFiles = walk(gpuiSrc, '.rs').concat(walk(join(gpuiRoot, 'crates', 'jade-core', 'src'), '.rs'));
const gpuiStrings = new Set();
const gpuiKeys = new Map(); // 正規化したキー → [出典]
for (const file of rsFiles) {
  const text = readFileSync(file, 'utf8').replace(/\\\r?\n\s*/g, '');
  const rel = relative(gpuiRoot, file).replaceAll('\\', '/');
  for (const m of text.matchAll(/"((?:[^"\\]|\\.)*)"/g)) {
    const s = m[1].replace(/\\(.)/g, '$1');
    gpuiStrings.add(s);
    gpuiStrings.add(s.replace(/\{[^{}]*\}/g, '{}')); // format! の {…} は {} にそろえる（Electron 版の ${…} と同じ形）
  }
  for (const m of text.matchAll(/(?:KeyBinding::new|shifted_symbol_key)\(\s*"([^"]+)"/g)) {
    // 「ctrl--」は Ctrl と -。最後の区切りより後ろがキー
    const raw = m[1].replace(/\\(.)/g, '$1');
    const parts = splitCombo(raw, '-');
    if (raw.endsWith('--')) parts.push('-');
    const k = normKey(parts);
    if (!k) continue;
    if (!gpuiKeys.has(k)) gpuiKeys.set(k, []);
    gpuiKeys.get(k).push(`${rel}:${lineOf(text, m.index)}`);
  }
}
// 対応表の gpui の欄が "…" なら、キーでも文字列リテラルで探す（KeyBinding でなく別の仕組みで受けるキー）
const hasGpui = (kind, name) => {
  if (/^".+"$/.test(name)) return gpuiStrings.has(name.slice(1, -1));
  return kind === 'key' ? gpuiKeys.has(name) : gpuiStrings.has(name);
};

// ---------- 対応表 ----------
const table = new Map();
const tableLines = readFileSync(tablePath, 'utf8').split(/\r?\n/);
const problems = [];
tableLines.slice(1).forEach((line, i) => {
  if (!line.trim()) return;
  const [kind, electron, gpui, note = ''] = line.split('\t');
  if (!kind || !electron || !gpui) problems.push(`parity-commands.tsv ${i + 2} 行目: 列が足りません: ${line}`);
  else table.set(`${kind}\t${electron}`, { gpui, note, line: i + 2 });
});

const unknown = [];
const known = [];
let same = 0;
let mapped = 0;
let skipped = 0;
for (const [id, it] of items) {
  const row = table.get(id);
  if (!row) {
    if (hasGpui(it.kind, it.name)) same++;
    else unknown.push(it);
    continue;
  }
  if (row.gpui === '−') skipped++;
  else if (row.gpui === '未') known.push({ ...it, note: row.note });
  else if (row.gpui.split(' | ').every((g) => hasGpui(it.kind, g))) mapped++;
  else problems.push(`parity-commands.tsv ${row.line} 行目: jade-gpui 側の「${row.gpui}」が見つかりません（${it.kind} ${it.name}）`);
}
for (const [id, row] of table) {
  if (!items.has(id)) problems.push(`parity-commands.tsv ${row.line} 行目: Electron 版に無くなりました: ${id.replace('\t', ' ')}`);
}

const fmt = (it) => `${it.kind}\t${it.name}\t${it.at.slice(0, 3).join(' ')}${it.at.length > 3 ? ` ほか ${it.at.length - 3}` : ''}`;
for (const p of problems) console.log(p);
for (const it of unknown) console.log(`対応表に無い: ${fmt(it)}`);
if (showKnown) for (const it of known) console.log(`分かっている劣化: ${fmt(it)}\t${it.note}`);
console.log(
  `Electron 版 ${items.size} 件: 同じ名前 ${same}・対応表で対応 ${mapped}・対象外 ${skipped}・分かっている劣化 ${known.length}・対応表に無い ${unknown.length}・表の問題 ${problems.length}`,
);
process.exit(unknown.length || problems.length ? 1 : 0);
