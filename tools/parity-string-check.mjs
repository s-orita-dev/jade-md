// Electron 版 Jade の、使う人に見える文（お知らせ・確認・説明の吹き出し・薄い字・空のときの文・エラー・ボタン）を抜き出し、
// jade-gpui のソースに同じ文があるかを調べる。メニュー・パレットの名前・キー・設定は parity-command-check.mjs が見る。
//   拾う所: renderer/**/*.js・main/*.js・main.js の文字列（コメントは除く。HTML を組み立てる文字列はタグの間の文に分ける）、
//           renderer/index.html のタグの間の文と title・data-tip・placeholder・aria-label
//   日本語（かな・漢字）を含む文だけを拾う。label: '…' の文は parity-command-check.mjs が見るので除く
//   jade-gpui: apps/jade-gpui/src・crates/jade-core/src の .rs の文字列リテラル
// 比べ方（${…} と {…} は {} にそろえる）:
//   同じ       : 同じ文がある
//   言い回し   : 空白・句読点・括弧・記号を除くと同じか、2 文字ずつの重なり（Dice 係数）が 0.6 以上の文がある
//   無い       : どちらでもない（場面ごと無いかもしれない）
// 「無い」は docs/parity-strings.tsv に状態（済 / 未 / −）を書く。列: ファイル / 文 / 状態 / jade-gpui の場所・文 / メモ。
// 表に無い「無い」、表にあるが Electron 版に無くなった文があれば、終了コードを 1 にする。
//
// 使い方: node tools/parity-string-check.mjs [--jade <Electron 版の場所>] [--gpui <jade-rs の場所>] [--table <対応表>]
//           [--list 同じ|言い回し|無い]（その組の文を全部出す）
import { readFileSync, readdirSync, statSync } from 'node:fs';
import { join, relative, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const args = process.argv.slice(2);
const argOf = (name) => (args.includes(name) ? args[args.indexOf(name) + 1] : undefined);

const JP = /[ぁ-んァ-ヶ一-龠]/;

function walk(dir, ext, skip = []) {
  const out = [];
  for (const name of readdirSync(dir)) {
    if (skip.includes(name)) continue;
    const p = join(dir, name);
    if (statSync(p).isDirectory()) out.push(...walk(p, ext, skip));
    else if (p.endsWith(ext)) out.push(p);
  }
  return out;
}
const lineOf = (text, index) => text.slice(0, index).split('\n').length;

// HTML のタグ・実体参照を外し、タグの間の文に分ける
function textsOfHtml(s) {
  return s
    .replace(/&nbsp;/g, ' ')
    .replace(/&amp;/g, '&')
    .replace(/&lt;/g, '<')
    .replace(/&gt;/g, '>')
    .replace(/&quot;/g, '"')
    .replace(/&#10;/g, '\n')
    .split(/<[^>]*>/)
    .map((t) => t.trim())
    .filter((t) => JP.test(t));
}
const unescapeJs = (s) => s.replace(/\\n/g, '\n').replace(/\\(.)/g, '$1');
export const norm = (s) => s.replace(/\$\{[^}]*\}|\{[^{}]*\}/g, '{}').trim();
// 言い回しの比べ方: 空白・句読点・括弧・記号を除く
const loose = (s) => norm(s).replace(/[\s、。・，．,.:：;；!！?？「」『』（）()\[\]【】<>＜＞"'`…\-－—〜~/／|｜]/g, '');
function bigrams(s) {
  const out = new Set();
  for (let i = 0; i < s.length - 1; i++) out.add(s.slice(i, i + 2));
  return out;
}
// 内容の語（漢字）がそろっているか: Electron 版の文の漢字のうち、jade-gpui の文に無いものが半分以下
// （括弧の補足を省いた文は言い回しの違いに残し、「削除」と「保存」のように語が違う文は外す）
const kanjiOf = (s) => new Set(s.match(/[一-龠々]/g) ?? []);
function sameContent(electron, gpui) {
  const a = kanjiOf(electron);
  const b = kanjiOf(gpui);
  const missing = [...a].filter((k) => !b.has(k)).length;
  return missing * 2 <= a.size;
}
const dice = (a, b) => {
  if (a.size + b.size === 0) return 0;
  let n = 0;
  for (const x of a) if (b.has(x)) n++;
  return (2 * n) / (a.size + b.size);
};

// 文字列の前の文脈から、どんな場面の文かを決める
function sceneOf(before) {
  const b = before.slice(-40);
  if (/toast\(\s*$/.test(b) || /toast\([^()]*$/.test(b)) return 'お知らせ';
  if (/(ask|confirm|askChoice|showMessageBox|dialog)\w*\([^]*$/.test(b)) return '確認';
  if (/alert\([^()]*$/.test(b)) return 'お知らせ';
  if (/Error\(\s*$/.test(b) || /reject\([^()]*$/.test(b)) return 'エラー';
  if (/title\s*[:=]\s*$|\.title\s*=\s*$|title="?$/.test(b)) return '吹き出し';
  if (/placeholder\s*[:=]\s*$/.test(b)) return '薄い字';
  if (/(hint|tip|text|message|detail|empty|desc)\s*:\s*$/.test(b)) return '説明';
  if (/\blabel\s*:\s*[^,]*$/.test(b)) return 'label';
  return '文';
}

// JS の文字列を 1 文字ずつ読んで取り出す。コメント・正規表現は飛ばし、テンプレートの ${…} の中の文字列も拾う
// （正規表現で読むと、${…} の中の別の文字列や、正規表現の中の日本語で崩れるため）。
// 戻り値: [{ raw: 中身（テンプレートは ${…} を {} にしたもの）, index: 始まりの位置 }]
export function stringsOfJs(src) {
  const out = [];
  let i = 0;
  let prev = ''; // 直前の意味のある文字（/ が正規表現か割り算かを見分ける）
  const readQuoted = (q) => {
    const start = i++;
    let s = '';
    while (i < src.length && src[i] !== q && src[i] !== '\n') {
      if (src[i] === '\\') (s += src.slice(i, i + 2)), (i += 2);
      else s += src[i++];
    }
    i++;
    out.push({ raw: s, index: start });
  };
  const readTemplate = () => {
    const start = i++;
    let s = '';
    while (i < src.length && src[i] !== '`') {
      if (src[i] === '\\') (s += src.slice(i, i + 2)), (i += 2);
      else if (src[i] === '$' && src[i + 1] === '{') (i += 2), (s += '{}'), readExpr(true);
      else s += src[i++];
    }
    i++;
    out.push({ raw: s, index: start });
  };
  const skipRegex = () => {
    i++;
    let inClass = false;
    while (i < src.length && src[i] !== '\n') {
      if (src[i] === '\\') i += 2;
      else if (src[i] === '/' && !inClass) break;
      else (inClass = src[i] === '[' ? true : src[i] === ']' ? false : inClass), i++;
    }
    i++;
    while (/[a-z]/.test(src[i] ?? '')) i++;
  };
  // 式を読む。inTemplate なら、対になる } で戻る
  function readExpr(inTemplate) {
    let depth = 0;
    while (i < src.length) {
      const c = src[i];
      if (c === '/' && src[i + 1] === '/') while (i < src.length && src[i] !== '\n') i++;
      else if (c === '/' && src[i + 1] === '*') i = src.indexOf('*/', i + 2) < 0 ? src.length : src.indexOf('*/', i + 2) + 2;
      else if (c === "'" || c === '"') readQuoted(c), (prev = 'a');
      else if (c === '`') readTemplate(), (prev = 'a');
      else if (c === '/' && !/[\w)\]$]/.test(prev)) skipRegex(), (prev = 'a');
      else {
        if (c === '{') depth++;
        if (c === '}' && depth-- === 0 && inTemplate) return void i++;
        if (!/\s/.test(c)) prev = c;
        i++;
      }
    }
  }
  readExpr(false);
  return out;
}

// ---------- Electron 版から抜き出す ----------
export function electronTexts(jadeDir) {
  const out = new Map(); // `${file}\t${text}` → { file, text, scene, at: [] }
  const add = (file, text, scene, at) => {
    const t = norm(text);
    if (!JP.test(t) || t.length < 2) return;
    const id = `${file}\t${t}`;
    if (!out.has(id)) out.set(id, { file, text: t, scene, at: [] });
    out.get(id).at.push(at);
  };
  const jsFiles = walk(join(jadeDir, 'renderer'), '.js', ['vendor', 'node_modules'])
    .concat(walk(join(jadeDir, 'main'), '.js'), [join(jadeDir, 'main.js')]);
  for (const file of jsFiles) {
    const src = readFileSync(file, 'utf8');
    const rel = relative(jadeDir, file).replaceAll('\\', '/');
    for (const m of stringsOfJs(src)) {
      const raw = m.raw;
      const before = src.slice(Math.max(0, m.index - 60), m.index);
      const scene = sceneOf(before);
      if (scene === 'label') continue;
      const at = `${rel}:${lineOf(src, m.index)}`;
      const text = unescapeJs(raw);
      if (/<[a-z][^>]*>/i.test(text)) for (const t of textsOfHtml(text)) add(rel, t, scene, at);
      else add(rel, text, scene, at);
    }
  }
  // index.html: 属性とタグの間の文
  const html = readFileSync(join(jadeDir, 'renderer', 'index.html'), 'utf8').replace(/<!--[\s\S]*?-->/g, (c) => c.replace(/[^\n]/g, ' '));
  for (const m of html.matchAll(/\b(title|data-tip|placeholder|aria-label)="([^"]*)"/g)) {
    const scene = m[1] === 'placeholder' ? '薄い字' : '吹き出し';
    for (const t of textsOfHtml(m[2])) add('renderer/index.html', t, scene, `renderer/index.html:${lineOf(html, m.index)}`);
  }
  for (const m of html.matchAll(/>([^<>]+)</g)) {
    for (const t of textsOfHtml(m[1])) add('renderer/index.html', t, '画面の文', `renderer/index.html:${lineOf(html, m.index)}`);
  }
  return [...out.values()];
}

// ---------- jade-gpui の文字列 ----------
export function gpuiTexts(gpuiRoot) {
  const files = walk(join(gpuiRoot, 'apps', 'jade-gpui', 'src'), '.rs').concat(walk(join(gpuiRoot, 'crates', 'jade-core', 'src'), '.rs'));
  const out = [];
  for (const file of files) {
    const text = readFileSync(file, 'utf8').replace(/\\\r?\n\s*/g, '');
    const rel = relative(gpuiRoot, file).replaceAll('\\', '/');
    for (const m of text.matchAll(/"((?:[^"\\]|\\.)*)"/g)) {
      const s = norm(m[1].replace(/\\n/g, '\n').replace(/\\(.)/g, '$1'));
      if (JP.test(s)) out.push({ text: s, at: `${rel}:${lineOf(text, m.index)}` });
    }
  }
  // 描画のページ（WebView2。HTML ブロック・図・式）の JS の文字列も、画面に出る文なので含める
  // （「[画像: …]」は page.html の JS にある。.rs だけを読んでいたので「無い」に見えていた）
  for (const file of walk(join(gpuiRoot, 'apps', 'jade-gpui', 'assets', 'webview'), '.html')) {
    const src = readFileSync(file, 'utf8');
    const rel = relative(gpuiRoot, file).replaceAll('\\', '/');
    for (const m of stringsOfJs(src)) {
      const s = norm(unescapeJs(m.raw));
      if (JP.test(s)) out.push({ text: s, at: `${rel}:${lineOf(src, m.index)}` });
    }
  }
  return out;
}

export function compare(electron, gpui) {
  const exact = new Set(gpui.map((g) => g.text));
  const looseMap = new Map(gpui.map((g) => [loose(g.text), g]));
  const grams = gpui.map((g) => ({ g, b: bigrams(loose(g.text)) }));
  for (const e of electron) {
    if (exact.has(e.text)) {
      e.match = '同じ';
      continue;
    }
    const l = loose(e.text);
    if (looseMap.has(l)) {
      e.match = '言い回し';
      e.near = looseMap.get(l);
      continue;
    }
    const eb = bigrams(l);
    let best = null;
    let score = 0;
    for (const { g, b } of grams) {
      const d = dice(eb, b);
      if (d > score) (score = d), (best = g);
    }
    // 2 文字ずつの重なりが近くても、内容の語（漢字）が半分より多く違えば、別の文とする。
    // 「該当するメモがありません」と「書き換えるメモがありません」のように、終わりの言い回しだけで近くなるため
    e.match = score >= 0.6 && sameContent(e.text, best.text) ? '言い回し' : '無い';
    e.near = best;
    e.score = score;
  }
  return electron;
}

if (process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1]) {
  const jadeDir = argOf('--jade') ?? process.env.JADE_DIR ?? 'C:\\projects\\Jade';
  const gpuiRoot = argOf('--gpui') ?? root;
  const tablePath = argOf('--table') ?? join(root, 'docs', 'parity-strings.tsv');
  const items = compare(electronTexts(jadeDir), gpuiTexts(gpuiRoot));
  const table = new Map();
  const problems = [];
  readFileSync(tablePath, 'utf8')
    .split(/\r?\n/)
    .slice(1)
    .forEach((line, i) => {
      if (!line.trim()) return;
      const [file, text, state, where = '', note = ''] = line.split('\t');
      if (!file || !text || !['済', '未', '−'].includes(state)) problems.push(`parity-strings.tsv ${i + 2} 行目: 列か状態（済 / 未 / −）が正しくありません`);
      else if (state === '−' && !note.trim()) problems.push(`parity-strings.tsv ${i + 2} 行目: − には理由（メモ）が要ります`);
      else table.set(`${file}\t${text}`, { state, where, note, row: i + 2 });
    });
  // 表の文は改行を ⏎ で書く（TSV の 1 行に収めるため）
  const flat = (s) => s.replace(/\n/g, '⏎');
  const idOf = (e) => `${e.file}\t${flat(e.text)}`;
  const ids = new Set(items.map(idOf));
  for (const [id, row] of table) if (!ids.has(id)) problems.push(`parity-strings.tsv ${row.row} 行目: Electron 版に無くなりました: ${id.replace('\t', ' ')}`);
  const list = argOf('--list');
  const unknown = items.filter((e) => e.match === '無い' && !table.has(idOf(e)));
  for (const p of problems) console.log(p);
  const show = list ? items.filter((e) => e.match === list) : unknown;
  for (const e of show) {
    const row = table.get(idOf(e));
    console.log(
      `${row ? `表で${row.state}` : list ?? '表に無い'}\t${e.file}\t${flat(e.text)}\t${e.scene}\t${e.at[0]}\t${e.near ? `${flat(e.near.text)}（${e.near.at}）` : ''}`,
    );
  }
  const n = (m) => items.filter((e) => e.match === m).length;
  const none = items.filter((e) => e.match === '無い');
  const t = (s) => none.filter((e) => table.get(idOf(e))?.state === s).length;
  const scenes = {};
  for (const e of none) scenes[e.scene] = (scenes[e.scene] ?? 0) + 1;
  console.log(`場面ごとの「無い」: ${Object.entries(scenes).map(([k, v]) => `${k} ${v}`).join('・')}`);
  console.log(
    `Electron 版の文 ${items.length} 件: 同じ ${n('同じ')}・言い回し ${n('言い回し')}・無い ${none.length}` +
      `（表で済 ${t('済')}・未 ${t('未')}・− ${t('−')}・表に無い ${unknown.length}）・表の問題 ${problems.length}`,
  );
  process.exit(unknown.length || problems.length ? 1 : 0);
}
