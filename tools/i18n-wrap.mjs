// 1 つの .rs の、まだ訳していない日本語の文字列リテラルを、訳を引く呼び出しで包む（docs/i18n.md の手順 2）。
//   包むのは、tools/i18n/todo-ja.tsv にある文だけ（訳さない物の一覧の文と、もう包んだ文には触らない）。
//   format!・write!・println! などの書式の文は包まない（tf! に替えて「名前 = 値」を書くのは手で。--list で場所を出す）。
//   包んだ後は、cargo build で型を確かめる（定数の中は tr が呼べないので n_ にする。--with n_）と、使い方を 1 つずつ読む
//   （文を比べる・覚える・ファイルに書く所は、包むと英語で動きが変わる。そこは戻して訳さない物の一覧に書く）。
//
// 使い方:
//   node tools/i18n-wrap.mjs <道> [--with tr|n_] [--line 10-200] [--dry]
//   node tools/i18n-wrap.mjs <道> --list     … 包めない書式の文（tf! に替える所）を出す
import { readFileSync, writeFileSync } from 'node:fs';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { escTsv, japaneseLiterals, lexRust } from './i18n-check.mjs';

const REPO = join(dirname(fileURLToPath(import.meta.url)), '..');

// 書式の文（format! などの最初の引数）か
const FORMAT_MACRO = /\b(?:format|write|writeln|print|println|eprint|eprintln|panic|format_args|tf)!\(\s*(?:[^,()]*,\s*)?$/;

export function wrapSource(src, file, todo, { with: fn = 'tr', from = 0, to = Infinity } = {}) {
  const { code } = lexRust(src);
  const pending = new Map();
  for (const row of todo) {
    const [f, text] = row.split('\t');
    if (f === file) pending.set(text, (pending.get(text) ?? 0) + 1);
  }
  const edits = [];
  const formats = [];
  for (const l of japaneseLiterals(src, file)) {
    if (l.wrap || l.line < from || l.line > to) continue;
    const k = escTsv(l.value);
    if (!pending.get(k)) continue;
    const before = code.slice(Math.max(0, l.start - 80), l.start);
    if (FORMAT_MACRO.test(before)) {
      formats.push(l);
      continue;
    }
    pending.set(k, pending.get(k) - 1);
    edits.push(l);
  }
  let out = src;
  for (const l of edits.sort((a, b) => b.start - a.start)) {
    out = `${out.slice(0, l.start)}${fn}(${out.slice(l.start, l.end)})${out.slice(l.end)}`;
  }
  return { out, wrapped: edits.length, formats };
}

function main() {
  const args = process.argv.slice(2);
  const file = args[0]?.replaceAll('\\', '/');
  if (!file) {
    console.error('使い方: node tools/i18n-wrap.mjs <道> [--with tr|n_] [--line 10-200] [--dry] [--list]');
    process.exit(1);
  }
  const argOf = (n) => (args.includes(n) ? args[args.indexOf(n) + 1] : undefined);
  const [from, to] = (argOf('--line') ?? '0-999999').split('-').map(Number);
  const todo = readFileSync(join(REPO, 'tools/i18n/todo-ja.tsv'), 'utf8').split('\n').slice(1).filter(Boolean).map((l) => l.replace(/\r$/, ''));
  const path = join(REPO, file);
  const raw = readFileSync(path, 'utf8');
  const crlf = raw.includes('\r\n');
  const src = raw.replace(/\r\n/g, '\n');
  const r = wrapSource(src, file, todo, { with: argOf('--with') ?? 'tr', from, to });
  if (args.includes('--list') || r.formats.length) {
    for (const f of r.formats) console.log(`書式の文（tf! に替える）: ${file}:${f.line}: ${escTsv(f.value)}`);
  }
  if (args.includes('--list') || args.includes('--dry')) {
    console.log(`包める文: ${r.wrapped} 件（書き換えていない）`);
    return;
  }
  writeFileSync(path, crlf ? r.out.replace(/\n/g, '\r\n') : r.out);
  console.log(`${r.wrapped} 件を ${argOf('--with') ?? 'tr'}(…) で包んだ。次: cargo build → 使い方を読む → node tools/i18n-check.mjs --update → --stub ${file}`);
}

if (process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1]) main();
