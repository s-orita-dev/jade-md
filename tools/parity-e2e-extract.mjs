// Electron 版 Jade の E2E（test/e2e/*.test.js）から、describe と it(...)・test(...) の名前を全部取り出す。
//   1 件 = ソースの it( か test( の 1 か所。ループの中のテンプレート文字列（`${name}: …`）は、展開せずにソースのまま 1 件と数える
//   （jade-rs で押さえているかは、ループのどの回でも同じ動きを見ているので、ソースの 1 か所ごとに決める）。
//   名前は「describe の名前 › … › it の名前」。describe の入れ子は、呼び出しの括弧の範囲で決める。
//
// 使い方: node tools/parity-e2e-extract.mjs [--jade <Electron 版の場所>] [--tsv]
//   既定: ファイルごとの件数と合計を出す
//   --tsv: 1 行 1 件で「ファイル <TAB> ケースの名前」を出す（docs/parity-e2e.tsv の先頭 2 列の元）
import { readFileSync, readdirSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

const CALLS = new Set(['describe', 'it', 'test']);
// 後に式が来る言葉。その後の / は割り算でなく正規表現の始まり
const BEFORE_EXPR = new Set(['return', 'typeof', 'instanceof', 'in', 'of', 'new', 'delete', 'void', 'throw', 'case', 'do', 'else', 'yield', 'await']);

// JS のソースを、文字列・テンプレート・コメント・正規表現を飛ばしながら読み、describe( / it( / test( の呼び出しを拾う。
// 返す値: [{ kind, name, line, start, end, after }]（name はソースのまま。start・end は呼び出しの括弧の位置、after は名前の文字列の次の位置）
export function callsOf(src) {
  const n = src.length;
  const lineAt = (pos) => src.slice(0, pos).split('\n').length;
  const calls = [];
  const opens = []; // まだ閉じていない括弧。describe などの呼び出しの括弧なら call を持つ
  // at の位置の文字列リテラルを読み、終わりの次の位置と中身を返す
  function readString(at) {
    const q = src[at];
    let j = at + 1;
    let depth = 0; // テンプレートの ${ … } の深さ
    while (j < n) {
      const c = src[j];
      if (c === '\\') {
        j += 2;
        continue;
      }
      if (depth === 0) {
        if (c === q) return { end: j + 1, body: src.slice(at + 1, j) };
        if (q === '`' && c === '$' && src[j + 1] === '{') (depth = 1), (j += 2);
        else j++;
        continue;
      }
      // ${ … } の中の文字列は、入れ子のまま読み飛ばす
      if (c === "'" || c === '"' || c === '`') j = readString(j).end;
      else {
        if (c === '{') depth++;
        else if (c === '}') depth--;
        j++;
      }
    }
    throw new Error(`${lineAt(at)} 行目: 文字列が閉じていません`);
  }
  let i = 0;
  let prev = ''; // 直前の記号。値（名前・文字列）の後なら 'a'。/ が正規表現か割り算かを見分ける
  while (i < n) {
    const c = src[i];
    if (/\s/.test(c)) {
      i++;
    } else if (c === '/' && src[i + 1] === '/') {
      while (i < n && src[i] !== '\n') i++;
    } else if (c === '/' && src[i + 1] === '*') {
      const e = src.indexOf('*/', i + 2);
      if (e < 0) throw new Error(`${lineAt(i)} 行目: コメントが閉じていません`);
      i = e + 2;
    } else if (c === "'" || c === '"' || c === '`') {
      i = readString(i).end;
      prev = 'a';
    } else if (c === '/' && prev !== 'a' && prev !== ')' && prev !== ']') {
      // 正規表現リテラル（直前が値でないときの /）。[…] の中の / では終わらない
      let j = i + 1;
      let inClass = false;
      while (j < n && src[j] !== '\n' && (src[j] !== '/' || inClass)) {
        if (src[j] === '\\') j++;
        else if (src[j] === '[') inClass = true;
        else if (src[j] === ']') inClass = false;
        j++;
      }
      i = j + 1;
      while (/[a-z]/.test(src[i] ?? '')) i++;
      prev = 'a';
    } else if (/[0-9]/.test(c) || (c === '.' && /[0-9]/.test(src[i + 1] ?? ''))) {
      // 数（100・2.5・1e3・0xff）。後の / は割り算
      while (i < n && /[\w.]/.test(src[i])) i++;
      prev = 'a';
    } else if (/[A-Za-z_$]/.test(c)) {
      let j = i;
      while (j < n && /[\w$]/.test(src[j])) j++;
      const word = src.slice(i, j);
      let k = j;
      while (/\s/.test(src[k] ?? '')) k++;
      let m = k + 1;
      while (/\s/.test(src[m] ?? '')) m++;
      // 最初の引数が文字列の呼び出しだけ（obj.test( のような、名前の前が . のものは除く）
      const isCall = CALLS.has(word) && src.slice(0, i).trimEnd().slice(-1) !== '.' && src[k] === '(' && /['"`]/.test(src[m] ?? '');
      if (isCall) {
        const name = readString(m);
        // after: 名前の文字列の次の位置（jade-rs の E2E の known( を見分けるため。parity-e2e-check.mjs）
        const call = { kind: word, name: name.body, line: lineAt(i), start: k, end: -1, after: name.end };
        calls.push(call);
        opens.push({ call });
        i = k + 1; // 名前の文字列は、続きでふつうの文字列として読み飛ばす
        prev = '(';
      } else {
        i = j;
        // return・typeof などの後の / は正規表現（値でなく、式の始まりを待つ言葉）
        prev = BEFORE_EXPR.has(word) ? '(' : 'a';
      }
    } else {
      if (c === '(' || c === '[' || c === '{') opens.push({ call: null });
      else if (c === ')' || c === ']' || c === '}') {
        const o = opens.pop();
        if (!o) throw new Error(`${lineAt(i)} 行目: 括弧が合いません`);
        if (o.call) o.call.end = i;
      }
      prev = c;
      i++;
    }
  }
  if (opens.length) throw new Error('括弧が閉じていません');
  return calls;
}

// 1 ファイルのケース: [{ name: 'describe › … › it', line }]
export function casesOf(src) {
  const calls = callsOf(src);
  const describes = calls.filter((c) => c.kind === 'describe');
  return calls
    .filter((c) => c.kind !== 'describe')
    .map((c) => {
      const path = describes.filter((d) => d.start < c.start && c.start < d.end).map((d) => d.name);
      return { name: [...path, c.name].join(' › '), line: c.line };
    });
}

// Electron 版の E2E の全部: { files, cases: [{ file, name, line }] }（ファイル名の順、ファイルの中はソースの順）
export function extract(jadeDir) {
  const dir = join(jadeDir, 'test', 'e2e');
  const files = readdirSync(dir)
    .filter((f) => f.endsWith('.test.js'))
    .sort();
  const cases = [];
  for (const file of files) {
    for (const c of casesOf(readFileSync(join(dir, file), 'utf8'))) cases.push({ file, ...c });
  }
  return { files, cases };
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const args = process.argv.slice(2);
  const argOf = (name) => (args.includes(name) ? args[args.indexOf(name) + 1] : undefined);
  const jadeDir = argOf('--jade') ?? process.env.JADE_DIR ?? 'C:\\projects\\Jade';
  const { files, cases } = extract(jadeDir);
  if (args.includes('--tsv')) {
    for (const c of cases) console.log(`${c.file}\t${c.name}`);
  } else {
    for (const f of files) console.log(`${f}\t${cases.filter((c) => c.file === f).length}`);
    console.log(`${files.length} ファイル・${cases.length} 件`);
  }
}
