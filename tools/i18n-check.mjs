// 画面の文の訳（docs/i18n.md）の見落としを止める。関門 ① で回す。
//   1. ソース（apps/jade-gpui/src・crates/jade-core/src の .rs。コメントとテスト（#[cfg(test)]・#[test] の付いた物）を除く）の、
//      かな・漢字を含む文字列リテラルが、次のどれかであること:
//        (a) 訳を引く呼び出しを通る: tr("…")・n_("…")・tf!("…", 名前 = 値)
//        (b) 訳さない物の一覧（tools/i18n/keep-ja.tsv）にある。理由を「種類: 説明」の形で 1 行ずつ書く（種類は KEEP_KINDS から選ぶ）
//        (c) まだ訳していない物の一覧（tools/i18n/todo-ja.tsv）にある。この一覧は減る方にしか変えられない
//            （枝の分かれ目（origin/main との merge-base）の一覧に無い行が増えたら落とす。cm-parity の known-quick.json と同じ考え。
//             分かれ目の一覧を読めないときは、見ていないことを 1 行出す）
//   2. 英語の表（<crate>/i18n/en/<src からの道>.tsv。1 行に「日本語<TAB>英語」）が:
//        鍵の順に並ぶ・鍵が重ならない・鍵がその .rs で訳を引く呼び出しに実在する・その .rs の訳を引く文が全部ある・
//        訳が空でない・訳にかな・漢字・全角の記号が無い・頭と終わりの空白が日本語と同じ・tf! の {名前} が日本語とそろう・
//        対訳の決まり（docs/i18n-glossary.md）の、引用符は “ ”・数と px の間は空白
//   3. tf! の文は、{名前} だけを使い（書式の指定・{}・{0} を使わない）、名前を全部、呼び出しの「名前 = 値」で渡す
//      （英語の側は、渡した値からしか埋められないため。format! の暗黙の取り込みは英語に届かない）
//
// 使い方:
//   node tools/i18n-check.mjs                 … 調べる。問題があれば 1 行ずつ出して、終了コード 1
//   node tools/i18n-check.mjs --update        … まだ訳していない物の一覧から、無くなった行を消す（足しはしない）・訳さない物の古い行を消す
//   node tools/i18n-check.mjs --todo <道>     … その .rs の、まだ訳していない物を出す（apps/jade-gpui/src/app/rename.rs など）
//   node tools/i18n-check.mjs --stub <道>     … その .rs の、訳を引くのに英語の表に無い行を「日本語<TAB>」の形で出す（表に貼って英語を書く）
//   node tools/i18n-check.mjs --count         … 残りの数（まだ訳していない物・訳さない物・訳した物）をファイルごとに出す
//   node tools/i18n-check.mjs --init          … まだ訳していない物の一覧を初めて作る（一覧が無いときだけ）
import { existsSync, readFileSync, readdirSync, statSync, writeFileSync, mkdirSync } from 'node:fs';
import { dirname, join, relative } from 'node:path';
import { fileURLToPath } from 'node:url';
import { execFileSync } from 'node:child_process';

const REPO = join(dirname(fileURLToPath(import.meta.url)), '..');
export const CRATES = ['apps/jade-gpui', 'crates/jade-core'];
const KEEP = 'tools/i18n/keep-ja.tsv';
const TODO = 'tools/i18n/todo-ja.tsv';
// 訳さない理由の種類（docs/i18n.md の手順 4）。理由の欄は「種類: 説明」
// 値の後ろの数え方（「{n} 件」「{n}個」）。英語では数の形（{n|one|other}）が要る
const COUNTED = (p) => new RegExp(`\\{${p}\\} ?(件|個|列|行|か所|箇所|分|時間|日|回|枚|つ|人|文字|語|秒|版|段)`);

export const KEEP_KINDS = ['比べる鍵', '保存する値', '突き合わせ', '固有の名前', '画面に出さない', '記号'];

// 日本語の文の字: かな・漢字と、全角の空白・記号（、。「」（）・＋ など。かな・漢字が無く全角のかっこだけの文も、英語の画面に残るので数える）
export const JA = /[\u3000-\u30ff\u3400-\u9fff\uf900-\ufaff\uff00-\uffef]/;
// 英語の訳に残ってはいけない字: かな・漢字と、全角の記号（、。「」（）・：など）
const NOT_EN = /[\u3000-\u30ff\u3400-\u9fff\uf900-\ufaff\uff00-\uffef]/;

// ---------- Rust のソースを読む ----------

// コメントと文字列リテラルを空白にしたソース（位置と改行は元のまま）と、文字列リテラルの一覧を返す。
//   literal: { value（エスケープを解いた中身）, raw（書いたままの中身）, start, end（引用符を含む範囲）, byte }
export function lexRust(src) {
  const code = src.split('');
  const literals = [];
  const blank = (a, b) => {
    for (let k = a; k < b; k++) if (code[k] !== '\n' && code[k] !== '\r') code[k] = ' ';
  };
  let i = 0;
  const n = src.length;
  while (i < n) {
    const c = src[i];
    const next = src[i + 1];
    if (c === '/' && next === '/') {
      const e = src.indexOf('\n', i);
      const end = e < 0 ? n : e;
      blank(i, end);
      i = end;
      continue;
    }
    if (c === '/' && next === '*') {
      let depth = 1;
      let k = i + 2;
      while (k < n && depth > 0) {
        if (src[k] === '/' && src[k + 1] === '*') (depth++, (k += 2));
        else if (src[k] === '*' && src[k + 1] === '/') (depth--, (k += 2));
        else k++;
      }
      blank(i, k);
      i = k;
      continue;
    }
    // 識別子の途中の r・b（for・br など）は文字列の頭ではない
    const prevIdent = i > 0 && /[A-Za-z0-9_]/.test(src[i - 1]);
    const raw = !prevIdent && src.slice(i).match(/^(b?r)(#*)"/);
    if (raw) {
      const hashes = raw[2];
      const open = i + raw[0].length;
      const close = src.indexOf(`"${hashes}`, open);
      const end = close < 0 ? n : close + 1 + hashes.length;
      const body = src.slice(open, close < 0 ? n : close);
      literals.push({ value: body, raw: body, start: i, end, byte: raw[1] === 'br' });
      blank(open, close < 0 ? n : close);
      i = end;
      continue;
    }
    const byte = !prevIdent && c === 'b' && next === '"';
    if (c === '"' || byte) {
      const open = i + (byte ? 2 : 1);
      let k = open;
      while (k < n && src[k] !== '"') k += src[k] === '\\' ? 2 : 1;
      const body = src.slice(open, k);
      literals.push({ value: unescapeRust(body), raw: body, start: i, end: k + 1, byte });
      blank(open, k);
      i = k + 1;
      continue;
    }
    if (c === "'") {
      // 文字のリテラル（'x'・'\n'・'\u{..}'）と、寿命の印（'a）を見分ける
      if (next === '\\') {
        const close = src.indexOf("'", i + 3);
        blank(i + 1, close);
        i = close + 1;
        continue;
      }
      const cp = src.codePointAt(i + 1);
      const w = cp > 0xffff ? 2 : 1;
      if (src[i + 1 + w] === "'") {
        blank(i + 1, i + 1 + w);
        i = i + 2 + w;
        continue;
      }
    }
    i++;
  }
  return { code: code.join(''), literals };
}

// Rust の文字列のエスケープを解く（\n・\t・\\・\"・\'・\0・\u{..}・\x..・行末の \ と続く空白）
export function unescapeRust(s) {
  return s.replace(/\\(\r?\n\s*|u\{([0-9a-fA-F]+)\}|x([0-9a-fA-F]{2})|.)/g, (m, e, u, x) => {
    if (u) return String.fromCodePoint(parseInt(u, 16));
    if (x) return String.fromCharCode(parseInt(x, 16));
    if (/^\r?\n/.test(e)) return '';
    return { n: '\n', t: '\t', r: '\r', 0: '\0' }[e] ?? e;
  });
}

// 対応する閉じ括弧の位置（code はコメントと文字列を空白にしたもの）
function matching(code, open) {
  const pairs = { '{': '}', '(': ')', '[': ']' };
  const stack = [];
  for (let k = open; k < code.length; k++) {
    const ch = code[k];
    if (pairs[ch]) stack.push(pairs[ch]);
    else if (ch === '}' || ch === ')' || ch === ']') {
      stack.pop();
      if (!stack.length) return k;
    }
  }
  return code.length;
}

// テストの範囲（#[cfg(test)]・#[test] の付いた項目）。[始め, 終わり] の並び
export function testRanges(code) {
  const out = [];
  for (const m of code.matchAll(/#\[(?:cfg\((?:all\()?test\b[^\]]*\)|test)\]/g)) {
    const from = m.index + m[0].length;
    const brace = code.indexOf('{', from);
    const semi = code.indexOf(';', from);
    if (brace >= 0 && (semi < 0 || brace < semi)) out.push([m.index, matching(code, brace)]);
    else out.push([m.index, semi < 0 ? code.length : semi]);
  }
  return out;
}

// リテラルの前の呼び出し（tr・n_・tf）。無ければ null
function wrapperOf(code, start) {
  const before = code.slice(Math.max(0, start - 60), start);
  const m = before.match(/(?:^|[^A-Za-z0-9_])(tr|n_|tf!|trc!)\(\s*$/);
  return m ? m[1].replace('!', '') : null;
}

// tf!( "…", a = x, b = y ) の名前（a・b）。リテラルの後ろから、呼び出しの閉じ括弧まで
function tfArgs(code, literalEnd) {
  const names = [];
  let depth = 0;
  let k = literalEnd;
  let seg = '';
  for (; k < code.length; k++) {
    const ch = code[k];
    if (ch === '(' || ch === '[' || ch === '{') depth++;
    else if (ch === ')' || ch === ']' || ch === '}') {
      if (depth === 0) break;
      depth--;
    }
    if (depth === 0 && ch === ',') {
      const m = seg.match(/^\s*([A-Za-z_][A-Za-z0-9_]*)\s*=(?!=)/);
      if (m) names.push(m[1]);
      seg = '';
    } else if (depth === 0) seg += ch;
    else seg += ' ';
  }
  const m = seg.match(/^\s*([A-Za-z_][A-Za-z0-9_]*)\s*=(?!=)/);
  if (m) names.push(m[1]);
  return names;
}

// 書式の文（Rust の format!）の {…} の中身の並び。{{ と }} は字
export function rustPlaceholders(s) {
  const out = [];
  for (let k = 0; k < s.length; k++) {
    if (s[k] === '{' && s[k + 1] === '{') k++;
    else if (s[k] === '}' && s[k + 1] === '}') k++;
    else if (s[k] === '{') {
      const close = s.indexOf('}', k);
      out.push(s.slice(k + 1, close < 0 ? s.length : close));
      k = close < 0 ? s.length : close;
    }
  }
  return out;
}

// 英語の表の文の {…} の名前の並び（{名前} と、数で形を変える {名前|1 のとき|ほか}）。形の崩れは文で返す
export function enPlaceholders(s) {
  const names = [];
  const errors = [];
  for (let k = 0; k < s.length; k++) {
    if (s[k] === '{' && s[k + 1] === '{') k++;
    else if (s[k] === '}' && s[k + 1] === '}') k++;
    else if (s[k] === '}') errors.push('対になる { の無い }（字の } は }} と書く）');
    else if (s[k] === '{') {
      const close = s.indexOf('}', k);
      if (close < 0) {
        errors.push('閉じていない {');
        break;
      }
      const body = s.slice(k + 1, close);
      const parts = body.split('|');
      if (!/^[A-Za-z_][A-Za-z0-9_]*$/.test(parts[0])) errors.push(`{${body}} の名前が識別子ではない`);
      else if (parts.length !== 1 && parts.length !== 3) errors.push(`{${body}} は {名前} か {名前|1 のとき|ほか} の形にする`);
      names.push(parts[0]);
      k = close;
    }
  }
  return { names, errors };
}

function walk(dir) {
  if (!existsSync(dir)) return [];
  return readdirSync(dir).flatMap((name) => {
    const p = join(dir, name);
    return statSync(p).isDirectory() ? walk(p) : [p];
  });
}
// 書き方で決まる「訳さない物」（理由）。一覧（keep-ja.tsv）に 1 つずつ書かずに済む物だけ。
//   before はリテラルの前のソース（コメントと文字列は空白）、file は道
export const KEEP_RULES = [
  { why: 'expect・panic・unreachable・assert の文（落ちたときの記録。開発者が読み、使う人に見せる文ではない）', test: (before) => /\.expect\(\s*$|\b(?:panic|unreachable|todo|unimplemented)!\(\s*$|\b(?:debug_)?assert(?:_eq|_ne)?!\([^;]*$/.test(before) },
  { why: 'E2E の命令の返事（tools/e2e だけが読む。JADE_E2E=1 のときだけ動く）', test: (before, file) => /\/src\/app\/e2e\//.test(file) },
  { why: '属性の中の文（#[expect(…, reason = "…")] など。コンパイラと読む人に向けた物）', test: (before) => /#!?\[[^\]]*$/.test(before) },
];

// 1 つの .rs の、かな・漢字を含む文字列リテラル（テストを除く）。{ file, line, value, wrap, args, kept（決まりで訳さない理由）}
export function japaneseLiterals(src, file = '') {
  const { code, literals } = lexRust(src);
  const tests = testRanges(code);
  const out = [];
  // trc!("日本語", "文脈") の文脈の文（画面に出ないので数えない）の始まり
  const contexts = new Set();
  literals.forEach((l, i) => {
    if (l.byte || !JA.test(l.value) || contexts.has(l.start)) return;
    if (tests.some(([a, b]) => l.start >= a && l.start <= b)) return;
    const wrap = wrapperOf(code, l.start);
    const line = src.slice(0, l.start).split('\n').length;
    const before = code.slice(Math.max(0, l.start - 300), l.start);
    const kept = wrap ? null : (KEEP_RULES.find((r) => r.test(before, file))?.why ?? null);
    let value = l.value;
    if (wrap === 'trc') {
      // 鍵は「日本語 + \u0001 + 文脈」（apps/jade-gpui/src/i18n.rs の trc!。表では \c と書く）
      const ctx = literals[i + 1];
      if (ctx && /^\s*,\s*$/.test(code.slice(l.end, ctx.start))) {
        contexts.add(ctx.start);
        value = `${l.value}\u0001${ctx.value}`;
      }
    }
    out.push({ file, line, value, wrap, kept, args: wrap === 'tf' ? tfArgs(code, l.end) : [], start: l.start, end: l.end });
  });
  return out;
}

// ---------- 表のファイル（TSV）----------

// 表の 1 欄のエスケープ（\n・\t・\\）
//   頭と終わりの空白は \s と書く（エディタが行末の空白を消しても、文が変わらないように。「テーマ: 」など）
export const escTsv = (s) =>
  s
    .replace(/\\/g, '\\\\')
    .replace(/\n/g, '\\n')
    .replace(/\t/g, '\\t')
    .replace(/\r/g, '\\r')
    .replace(/\u0001/g, '\\c')
    .replace(/^ +| +$/g, (m) => '\\s'.repeat(m.length));
export const unescTsv = (s) => s.replace(/\\(.)/g, (m, e) => ({ n: '\n', t: '\t', r: '\r', s: ' ', c: '\u0001', '\\': '\\' })[e] ?? m);

// 英語の表を読む。[{ key, en, line }] と問題
export function parseTable(text, name = '') {
  const rows = [];
  const problems = [];
  // 作業ツリーの設定で CRLF になっていても読む（.gitattributes で LF にしてある）
  const lines = text.replace(/\r\n/g, '\n').split('\n');
  if (lines.at(-1) !== '') problems.push(`${name}: 最後の行の後に改行が要る`);
  if (lines[0] !== '日本語\t英語') problems.push(`${name}:1: 1 行目は見出し「日本語<TAB>英語」にする`);
  lines.forEach((line, i) => {
    if (i === 0 || !line) return;
    const cols = line.split('\t');
    if (cols.length !== 2) {
      problems.push(`${name}:${i + 1}: 「日本語<TAB>英語」の 2 列にする（${cols.length} 列ある）`);
      return;
    }
    rows.push({ key: unescTsv(cols[0]), en: unescTsv(cols[1]), line: i + 1 });
  });
  return { rows, problems };
}

// 鍵の順（UTF-16 の並び。Rust の側も同じ順で探す必要は無いが、差分を読みやすくするため決まった順にする）
const byKey = (a, b) => (a < b ? -1 : a > b ? 1 : 0);

// 1 つの表の中身を、その .rs の訳を引く文と比べる
export function checkTable(name, text, wrapped) {
  const { rows, problems } = parseTable(text, name);
  const want = new Map(wrapped.map((w) => [w.value, w]));
  const seen = new Set();
  rows.forEach((r, i) => {
    const at = `${name}:${r.line}`;
    if (i > 0 && byKey(rows[i - 1].key, r.key) >= 0) problems.push(`${at}: 鍵の順に並べる（前の行「${rows[i - 1].key}」の後に来ない）`);
    seen.add(r.key);
    const w = want.get(r.key);
    if (!w) {
      problems.push(`${at}: 鍵「${r.key}」は、対の .rs で tr・n_・tf! を通っていない（古い行なら消す）`);
      return;
    }
    if (!r.en.trim()) problems.push(`${at}: 「${r.key}」の訳が空`);
    if (NOT_EN.test(r.en)) problems.push(`${at}: 「${r.key}」の訳にかな・漢字・全角の記号が残っている: ${r.en}`);
    // 鍵にもまっすぐの " がある行は、引用ではなく字そのもの（名前に使えない字の一覧「\ / : * ? " < > |」）
    if (r.en.includes('"') && !r.key.includes('"')) problems.push(`${at}: 「${r.key}」の訳の引用符は “ ” にする（まっすぐの " は使わない。docs/i18n-glossary.md）: ${r.en}`);
    // {n}px も、埋めると 14px になるので止める
    if (/[\d}]px\b/.test(r.en)) problems.push(`${at}: 「${r.key}」の訳の数と px の間に空白を置く（1 px。docs/i18n-glossary.md）: ${r.en}`);
    const lead = (s) => s.match(/^\s*/)[0];
    const trail = (s) => s.match(/\s*$/)[0];
    // 日本語の頭・終わりの空白（「テーマ: 」の後ろなど、続けて字を足す所）は、英語でも残す。
    //   英語だけに足す空白（「や 」→「 and 」の頭）は、語を分けるのに要るので許す
    if ((lead(r.key) && lead(r.key) !== lead(r.en)) || (trail(r.key) && trail(r.key) !== trail(r.en))) problems.push(`${at}: 「${r.key}」の頭と終わりの空白を、日本語とそろえる`);
    const en = enPlaceholders(r.en);
    for (const e of en.errors) problems.push(`${at}: ${e}`);
    if (w.wrap === 'tf') {
      const ja = new Set(rustPlaceholders(r.key));
      const got = new Set(en.names);
      const missing = [...ja].filter((x) => !got.has(x));
      const extra = [...got].filter((x) => !ja.has(x));
      if (missing.length || extra.length) problems.push(`${at}: 「${r.key}」の {名前} が日本語とそろわない（足りない: ${missing.join(',') || 'なし'}・多い: ${extra.join(',') || 'なし'}）`);
      // 数の形の書き忘れ: 日本語が「{n} 件」のように数を数えるのに、英語が {n|…|…} の無い「{n} items」（1 のとき「1 items」）
      for (const p of ja) {
        if (!COUNTED(p).test(r.key) || r.en.includes(`{${p}|`)) continue;
        //   後ろが複数の名詞（s で終わる語）のときだけ見る（「{n} more」「{n} selected」「{n} new」は数の形が要らない）
        const after = r.en.match(new RegExp(`\\{${p}\\} ([A-Za-z]+)`))?.[1];
        if (after && /s$/.test(after) && !/^(is|was|has|does)$/.test(after)) problems.push(`${at}: 「${r.key}」の英語に数の形が無い（{${p}} {${p}|one|other} の形にする。docs/i18n.md）: ${r.en}`);
      }
    } else if (en.names.length) {
      problems.push(`${at}: 「${r.key}」は tr・n_ なので値を埋められない（{名前} を使うなら tf! にする。字の { は {{ と書く）`);
    }
  });
  for (const w of want.values()) {
    if (!seen.has(w.value)) problems.push(`${w.file}:${w.line}: 「${w.value}」の英語が ${name} に無い（node tools/i18n-check.mjs --stub ${w.file} で行を出せる）`);
  }
  return problems;
}

// tf! の呼び出しの形
export function checkTf(lit) {
  const problems = [];
  const at = `${lit.file}:${lit.line}`;
  const ph = rustPlaceholders(lit.value);
  for (const p of ph) {
    if (!/^[A-Za-z_][A-Za-z0-9_]*$/.test(p)) problems.push(`${at}: tf! の「{${p}}」は {名前} の形にする（書式の指定・{}・{0} は、前もって文字にして名前で渡す）`);
    else if (!lit.args.includes(p)) problems.push(`${at}: tf! の {${p}} を「${p} = 値」で渡す（暗黙の取り込みは英語に届かない）`);
  }
  // {ratio:.1} の形の崩れは上で 1 度だけ言う。名前の部分で使っているかを見る
  const names = ph.map((p) => p.split(':')[0]);
  for (const a of lit.args) if (!names.includes(a)) problems.push(`${at}: tf! の ${a} = … を文で使っていない`);
  return problems;
}

// ---------- 全体 ----------

export function collect(repo = REPO) {
  const literals = [];
  const tables = new Map(); // .rs の道 → { path, text }
  for (const crate of CRATES) {
    for (const p of walk(join(repo, crate, 'src'))) {
      if (!p.endsWith('.rs')) continue;
      // 作業ツリーの CRLF は LF にそろえる（rustc も、文字列の中の CRLF を LF として読む）
      const src = readFileSync(p, 'utf8').replace(/\r\n/g, '\n');
      literals.push(...japaneseLiterals(src, relative(repo, p).replaceAll('\\', '/')));
    }
    for (const p of walk(join(repo, crate, 'i18n', 'en'))) {
      const r = relative(join(repo, crate, 'i18n', 'en'), p).replaceAll('\\', '/');
      tables.set(`${crate}/src/${r.replace(/\.tsv$/, '.rs')}`, { path: relative(repo, p).replaceAll('\\', '/'), text: readFileSync(p, 'utf8'), tsv: p.endsWith('.tsv') });
    }
  }
  return { literals, tables };
}

const keyOf = (file, value) => `${file}\t${escTsv(value)}`;

// 多重集合の差（a にあって b に無い分）
function minus(a, b) {
  const left = new Map();
  for (const x of b) left.set(x, (left.get(x) ?? 0) + 1);
  const out = [];
  for (const x of a) {
    const k = left.get(x) ?? 0;
    if (k > 0) left.set(x, k - 1);
    else out.push(x);
  }
  return out;
}

function readList(repo, path) {
  const full = join(repo, path);
  if (!existsSync(full)) return null;
  const lines = readFileSync(full, 'utf8').split('\n');
  return { header: lines[0], rows: lines.slice(1).filter(Boolean).map((l) => l.replace(/\r$/, '')) };
}

// 枝の分かれ目（origin/main との merge-base）の、まだ訳していない物の一覧。取れなければ null
function baseTodo(repo) {
  try {
    const git = (...a) => execFileSync('git', a, { cwd: repo, encoding: 'utf8', stdio: ['ignore', 'pipe', 'ignore'] }).trim();
    const base = git('merge-base', 'HEAD', 'origin/main');
    return git('show', `${base}:${TODO}`).split('\n').slice(1).filter(Boolean).map((l) => l.replace(/\r$/, ''));
  } catch {
    return null;
  }
}

export function check(repo = REPO, { base = baseTodo(repo) } = {}) {
  const problems = [];
  // 落とさないが、黙らずに出す物（減る方かを見られなかった、など）
  const notes = [];
  const { literals, tables } = collect(repo);
  const keep = readList(repo, KEEP);
  const todo = readList(repo, TODO);
  if (!keep) problems.push(`${KEEP} が無い`);
  if (!todo) problems.push(`${TODO} が無い（初めてなら --init で作る）`);
  // 訳さない物: 「道<TAB>文<TAB>理由」
  const keepKeys = [];
  for (const [i, row] of (keep?.rows ?? []).entries()) {
    const cols = row.split('\t');
    if (cols.length !== 3 || !cols[2].trim()) problems.push(`${KEEP}:${i + 2}: 「道<TAB>文<TAB>理由」の 3 列にする（理由を書く）`);
    else {
      const [kind, ...why] = cols[2].split(': ');
      if (!KEEP_KINDS.includes(kind) || !why.join(': ').trim())
        problems.push(`${KEEP}:${i + 2}: 理由は「種類: 説明」の形にし、種類は ${KEEP_KINDS.join('・')} から選ぶ（今は「${cols[2]}」）`);
    }
    keepKeys.push(`${cols[0]}\t${cols[1]}`);
  }
  const unwrapped = literals.filter((l) => !l.wrap && !l.kept).map((l) => keyOf(l.file, l.value));
  const afterKeep = minus(unwrapped, keepKeys);
  const todoRows = todo?.rows ?? [];
  const unlisted = minus(afterKeep, todoRows);
  for (const k of unlisted) {
    const [file, text] = k.split('\t');
    const l = literals.find((x) => x.file === file && escTsv(x.value) === text && !x.wrap);
    problems.push(`${file}:${l?.line ?? '?'}: 「${unescTsv(text)}」を tr("…")・n_("…")・tf!("…", 名前 = 値) で訳を引くか、訳さないなら ${KEEP} に理由と書く（${TODO} には足せない）`);
  }
  const staleTodo = minus(todoRows, afterKeep);
  if (staleTodo.length) problems.push(`${TODO}: もう無い行が ${staleTodo.length} 行（訳した・消した物）。node tools/i18n-check.mjs --update で消す（例: ${staleTodo[0].replace('\t', ' ')}）`);
  const staleKeep = minus(keepKeys, unwrapped);
  if (staleKeep.length) problems.push(`${KEEP}: もう無い行が ${staleKeep.length} 行。node tools/i18n-check.mjs --update で消す（例: ${staleKeep[0].replace('\t', ' ')}）`);
  // 減る方にしか変えない
  if (base) {
    const added = minus(todoRows, base);
    for (const k of added) problems.push(`${TODO}: 枝の分かれ目に無い行を足した: ${k.replace('\t', ' ')}（まだ訳していない物は増やせない。訳を引くか、${KEEP} に理由と書く）`);
  } else {
    notes.push(`${TODO}: 減る方にしか変えていないかを見ていない（枝の分かれ目（origin/main との merge-base）の一覧を git で読めない。分かれ目に一覧が無い枝か、origin/main が無い）`);
  }
  // 並び
  const sorted = [...todoRows].sort(byKey);
  if (todoRows.join('\n') !== sorted.join('\n')) problems.push(`${TODO}: 道と文の順に並べる（--update で並べ直す）`);
  // tf! の形
  for (const l of literals.filter((x) => x.wrap === 'tf')) problems.push(...checkTf(l));
  // 英語の表
  const wrappedBy = new Map();
  for (const l of literals.filter((x) => x.wrap)) {
    if (!wrappedBy.has(l.file)) wrappedBy.set(l.file, []);
    wrappedBy.get(l.file).push(l);
  }
  // 同じ鍵が同じ crate の 2 つの表にあるなら、訳が同じ（実行の時は 1 つの表にまとめて引くので、違えばどちらが出るか決まらない）
  const seenEn = new Map();
  for (const [file, t] of tables) {
    if (!t.tsv) continue;
    const crate = CRATES.find((c) => file.startsWith(`${c}/`));
    for (const r of parseTable(t.text).rows) {
      const k = `${crate}\t${r.key}`;
      const prev = seenEn.get(k);
      if (prev && prev.en !== r.en) problems.push(`${t.path}:${r.line}: 「${r.key}」の訳が ${prev.path} と違う（同じ鍵は同じ訳にする）`);
      else if (!prev) seenEn.set(k, { en: r.en, path: t.path });
    }
  }
  for (const [file, t] of tables) {
    if (!t.tsv) {
      problems.push(`${t.path}: 英語の表は .tsv にする`);
      continue;
    }
    if (!existsSync(join(repo, file))) {
      problems.push(`${t.path}: 対の ${file} が無い（表の道は src からの道と同じにする）`);
      continue;
    }
    problems.push(...checkTable(t.path, t.text, wrappedBy.get(file) ?? []));
  }
  for (const [file, ws] of wrappedBy) {
    if (!tables.has(file)) {
      const crate = CRATES.find((c) => file.startsWith(`${c}/`));
      problems.push(`${file}: 訳を引く文が ${ws.length} 件あるのに、英語の表（${crate}/i18n/en/${file.slice(crate.length + 5).replace(/\.rs$/, '.tsv')}）が無い`);
    }
  }
  return { problems, notes, literals, keepKeys, todoRows, afterKeep, unwrapped };
}

function writeList(repo, path, header, rows) {
  mkdirSync(dirname(join(repo, path)), { recursive: true });
  writeFileSync(join(repo, path), [header, ...rows].join('\n') + '\n');
}

const TODO_HEADER = '道\t文（まだ訳していない物。減る方にしか変えない。tools/i18n-check.mjs）';
const KEEP_HEADER = '道\t文\t訳さない理由（tools/i18n-check.mjs）';

function main() {
  const args = process.argv.slice(2);
  const argOf = (name) => (args.includes(name) ? args[args.indexOf(name) + 1] : undefined);
  if (args.includes('--init')) {
    if (existsSync(join(REPO, TODO))) {
      console.error(`${TODO} はもうある（--init は初めの 1 回だけ。減らすのは --update）`);
      process.exit(1);
    }
    const r = check(REPO, { base: null });
    const rows = minus(r.unwrapped, r.keepKeys).sort(byKey);
    writeList(REPO, TODO, TODO_HEADER, rows);
    if (!existsSync(join(REPO, KEEP))) writeList(REPO, KEEP, KEEP_HEADER, []);
    console.log(`${TODO} に ${rows.length} 行を書いた`);
    return;
  }
  if (args.includes('--update')) {
    const r = check(REPO, { base: null });
    // まだ訳していない物: 今もある行だけを残す（足さない）
    const keepRows = readList(REPO, KEEP)?.rows ?? [];
    const keepLeft = minus(keepRows.map((row) => row.split('\t').slice(0, 2).join('\t')), minus(r.keepKeys, r.unwrapped));
    const keepOut = [];
    const pool = [...keepLeft];
    for (const row of keepRows) {
      const k = row.split('\t').slice(0, 2).join('\t');
      const at = pool.indexOf(k);
      if (at >= 0) {
        pool.splice(at, 1);
        keepOut.push(row);
      }
    }
    const stale = minus(r.todoRows, r.afterKeep);
    const rows = minus(r.todoRows, stale).sort(byKey);
    writeList(REPO, TODO, TODO_HEADER, rows);
    writeList(REPO, KEEP, KEEP_HEADER, keepOut.sort(byKey));
    console.log(`${TODO}: ${stale.length} 行を消した（残り ${rows.length} 行）。${KEEP}: ${keepRows.length - keepOut.length} 行を消した`);
    return;
  }
  if (args.includes('--todo')) {
    const file = argOf('--todo').replaceAll('\\', '/');
    const { literals } = collect();
    const todo = readList(REPO, TODO)?.rows ?? [];
    const set = new Set(todo);
    for (const l of literals.filter((x) => x.file === file && !x.wrap && set.has(keyOf(x.file, x.value)))) console.log(`${l.line}\t${escTsv(l.value)}`);
    return;
  }
  if (args.includes('--stub')) {
    const file = argOf('--stub').replaceAll('\\', '/');
    const { literals, tables } = collect();
    const have = new Set(tables.has(file) ? parseTable(tables.get(file).text).rows.map((r) => r.key) : []);
    const out = [...new Set(literals.filter((x) => x.file === file && x.wrap && !have.has(x.value)).map((x) => x.value))].sort(byKey);
    for (const v of out) console.log(`${escTsv(v)}\t`);
    return;
  }
  if (args.includes('--sort')) {
    // 英語の表を、鍵の順に並べ直す（訳を書く時は順を気にせず足し、最後にこれで並べる）
    const { tables } = collect();
    for (const t of tables.values()) {
      if (!t.tsv) continue;
      const { rows } = parseTable(t.text);
      rows.sort((a, b) => byKey(a.key, b.key));
      writeFileSync(join(REPO, t.path), ['日本語\t英語', ...rows.map((r) => `${escTsv(r.key)}\t${escTsv(r.en)}`)].join('\n') + '\n');
    }
    console.log(`${tables.size} 個の表を並べ直した`);
    return;
  }
  if (args.includes('--count')) {
    const r = check(REPO, { base: null });
    const per = new Map();
    const bump = (file, k) => {
      if (!per.has(file)) per.set(file, { todo: 0, keep: 0, done: 0 });
      per.get(file)[k]++;
    };
    for (const row of r.todoRows) bump(row.split('\t')[0], 'todo');
    for (const k of r.keepKeys) bump(k.split('\t')[0], 'keep');
    for (const l of r.literals.filter((x) => x.kept)) bump(l.file, 'keep');
    for (const l of r.literals.filter((x) => x.wrap)) bump(l.file, 'done');
    const rows = [...per].sort((a, b) => b[1].todo - a[1].todo);
    for (const [file, c] of rows) console.log(`${String(c.todo).padStart(4)} まだ  ${String(c.keep).padStart(3)} 訳さない  ${String(c.done).padStart(4)} 訳した  ${file}`);
    const sum = (k) => rows.reduce((s, [, c]) => s + c[k], 0);
    console.log(`合わせて: まだ訳していない ${sum('todo')}・訳さない ${sum('keep')}・訳した ${sum('done')}`);
    return;
  }
  const { problems, notes } = check();
  for (const n of notes) console.log(`（知らせ）${n}`);
  for (const p of problems) console.log(p);
  if (problems.length) {
    console.log(`訳の見落とし: ${problems.length} 件（決まりは docs/i18n.md）`);
    process.exit(1);
  }
  console.log('訳の見落とし: なし');
}

if (process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1]) main();
