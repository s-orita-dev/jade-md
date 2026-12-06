// 編集欄（Editor）の update の中から、同じ編集欄を read する道を止める。
//   GPUI は update の間、その実体を表から抜いておくので、read すると
//   「cannot read jade_gpui::editor::Editor while it is already being updated」で落ちる（窓の手続きの中なので、そのまま終わる）。
//   2.6.0 で、自分のメモへのリンクに Ctrl を押して乗せると落ちた: 編集欄が update の中で呼ぶ呼び返し（PreviewSource。
//   `&App` を受け取る）の中で、アプリが開いている編集欄を read していた。リンク先が自分なら、それは update の中の編集欄そのもの。
//
//   止め方は型で: 編集欄は、アプリの物を読める呼び返し（`&App` を受け取る Fn）を持たない。アプリの物が要るときは、知らせ
//   （cx.emit。update の後に届く）でアプリに頼み、返事を受ける（リンクのプレビューは EditorEvent::WantPreview）。
//   こうすると、編集欄の update の中でアプリのコードが走る道が無くなり、呼び返しの中身を正規表現で追わなくてよい。
//   この道具が見るのは、その型の決まりと、編集欄が自分を読む書き方だけ:
//   1. editor/ の中で、`&App` を受け取る Fn の型を書かない。書き方は dyn Fn(…)・impl Fn(…)・dyn for<'a> Fn(…)・
//      where F: Fn(…) と <F: Fn(…)>（境界）・fn(…)（関数の指し）。引数は &App・&mut App・&'a App・&'a mut App・
//      &gpui::App と、そのファイルで App に付けた別名（type A = App;・use gpui::App as A;）
//   2. editor/ の中で、自分の実体を読まない・書き換えない（update の中の update も同じに落ちる）。
//      cx.entity().read(…)・.update(…)、let me = cx.entity() の後の me.read(…)（別名の 2 段 let m2 = me.clone() も）、
//      cx.read_entity(&cx.entity(), …)・Entity::read(&cx.entity(), …)、弱い参照を upgrade して読む・書き換える
//   rustfmt が式を折った形（`cx` ↵ `.entity()` ↵ `.read(cx)`）も見るよう、文（; と { } で区切る）の中の空白を詰めてから探す。
//   見ないもの: 型の別名を 2 段重ねた App（type A = App; type B = A;）、ほかのファイルで付けた別名、マクロの中
//   当たらない所は、同じ文の中か 1 つ上の行に「// reentry-lint: 理由」と書く。
//
//   node tools/reentry-lint.mjs   apps/jade-gpui/src/editor の .rs を見る（関門 ①。tools/gate.ps1）。見つければ ファイル:行 を出して終了コード 1
import { readFileSync, readdirSync, statSync } from 'node:fs';
import { join, relative } from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = join(fileURLToPath(new URL('.', import.meta.url)), '..');
const ALLOW = 'reentry-lint:';

/** 行のコメント（// から行末）を消す。文字列の中の // は気にしない（editor/ の中で困る所は無い） */
const stripComment = (l) => {
  const i = l.indexOf('//');
  return i < 0 ? l : l.slice(0, i);
};

/** 文（; { } で区切った塊）ごとに、空白を詰めた中身と、始まりの行（1 から）を返す */
export function statements(text) {
  const lines = text.split(/\r?\n/);
  const out = [];
  let buf = '';
  let start = 0;
  let allow = false;
  lines.forEach((raw, i) => {
    if (raw.includes(ALLOW)) allow = true;
    const l = stripComment(raw);
    for (const ch of l) {
      if (!buf.trim()) start = i;
      if (ch === ';' || ch === '{' || ch === '}') {
        if (buf.trim()) out.push({ line: start + 1, code: buf.replace(/\s+/g, ''), allow });
        buf = '';
        allow = raw.includes(ALLOW);
      } else buf += ch;
    }
    buf += ' ';
  });
  if (buf.trim()) out.push({ line: start + 1, code: buf.replace(/\s+/g, ''), allow });
  return out;
}

// 1: &App を受け取る Fn の型。空白を詰めた後なので、dyn と Fn の間の空白は無い（dynFn・implFn）。
//   関数の定義（fn 名前(…)）は fn名前( になるので、関数の指しの形（fn(）には当たらない
const ARGS = '\\(([^()]*(?:\\([^()]*\\)[^()]*)*)\\)';
const APP_FN = new RegExp('(?:^|dyn|impl|[^A-Za-z0-9_])(?:for<[^>]*>)?Fn(?:Mut|Once)?' + ARGS, 'g');
const FN_PTR = new RegExp('(?:^|[^A-Za-z0-9_])(?:unsafe)?(?:extern"[^"]*")?fn' + ARGS, 'g');

/** App を指す名前（App と、このファイルで付けた別名）を受け取る参照（&App・&mut App・&'a App・&gpui::App） */
function appRef(names) {
  return new RegExp("&(?:'[A-Za-z_][A-Za-z0-9_]*?)?(?:mut)?(?:gpui::)?(?:" + names.join('|') + ')(?![A-Za-z0-9_])');
}

/** このファイルで App に付けた別名（type A = App;・use gpui::App as A;・use gpui::{App as A, …}） */
function appNames(stmts) {
  const names = new Set(['App']);
  for (const s of stmts) {
    const t = /^(?:pub(?:\([^)]*\))?)?type(\w+)=(?:gpui::)?App$/.exec(s.code);
    if (t) names.add(t[1]);
    for (const u of s.code.matchAll(/(?:^|[,{:])Appas(\w+)/g)) names.add(u[1]);
  }
  return [...names];
}

// 2: 自分を読む・書き換える
const USE = '(?:read|read_with|update|update_in)';
const SELF_READS = [
  new RegExp('cx\\.entity\\(\\)\\.' + USE + '\\('),
  /(?:read|update)_entity\(&cx\.entity\(\)/,
  new RegExp('Entity::' + USE + '\\(&cx\\.entity\\(\\)'),
  new RegExp('\\.upgrade\\(\\)[^;]*?\\.' + USE + '\\('),
];

/** cx.entity() を入れた名前（let me = cx.entity()。別名の 2 段 let m2 = me.clone() も、名前が増えなくなるまで追う） */
function selfNames(stmts) {
  const names = new Set();
  for (let grew = true; grew; ) {
    grew = false;
    for (const s of stmts) {
      const m = /^let(?:mut)?(\w+)(?::[^=]*)?=(cx\.entity\(\)|\w+)(?:\.clone\(\))?$/.exec(s.code);
      if (m && !names.has(m[1]) && (m[2] === 'cx.entity()' || names.has(m[2]))) {
        names.add(m[1]);
        grew = true;
      }
    }
  }
  return [...names];
}

/** 1 つのファイルの中身から、[{ line, what }] を返す */
export function findInSource(text) {
  const found = [];
  const stmts = statements(text);
  const app = appRef(appNames(stmts));
  const mine = selfNames(stmts).map((n) => ({
    n,
    re: new RegExp('(?:^|[^\\w.])' + n + '\\.' + USE + '\\(|(?:read|update)_entity\\(&' + n + '[,)]|Entity::' + USE + '\\(&' + n + '[,)]'),
  }));
  for (const s of stmts) {
    if (s.allow) continue;
    if ([...s.code.matchAll(APP_FN), ...s.code.matchAll(FN_PTR)].some((m) => app.test(m[1]))) {
      found.push({ line: s.line, what: '&App を受け取る呼び返しの型' });
    }
    if (SELF_READS.some((re) => re.test(s.code))) found.push({ line: s.line, what: '自分の実体を読む' });
    for (const { n, re } of mine) {
      if (re.test(s.code)) found.push({ line: s.line, what: `自分の実体（${n} = cx.entity()）を読む` });
    }
  }
  return found;
}

function rustFiles(dir) {
  const out = [];
  for (const name of readdirSync(dir)) {
    const p = join(dir, name);
    if (statSync(p).isDirectory()) out.push(...rustFiles(p));
    else if (name.endsWith('.rs')) out.push(p);
  }
  return out;
}

/** リポジトリの apps/jade-gpui/src/editor を見る。[{ file, line, what }] */
export function scan(root = ROOT) {
  const found = [];
  for (const f of rustFiles(join(root, 'apps', 'jade-gpui', 'src', 'editor'))) {
    for (const x of findInSource(readFileSync(f, 'utf8'))) found.push({ file: relative(root, f).replaceAll('\\', '/'), ...x });
  }
  return found;
}

if (process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1]) {
  const found = scan();
  if (found.length) {
    console.log('編集欄の update の中から、同じ編集欄を読む道です。読むと「already being updated」で落ちます（2.6.0）。');
    console.log('アプリの物が要るときは、知らせ（cx.emit）で頼んで返事を受けてください（EditorEvent::WantPreview と同じ形）。');
    console.log('当たらない所は「// reentry-lint: 理由」:');
    for (const f of found) console.log(`  ${f.file}:${f.line}  ${f.what}`);
    process.exit(1);
  }
  console.log('編集欄の入れ子の read: 無し');
}
