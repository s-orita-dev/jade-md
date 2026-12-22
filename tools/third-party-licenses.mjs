#!/usr/bin/env node
// 配る物（Jade.exe）に入っている、第三者のソフトウェアのライセンスの一覧を作る。
//
//   node tools/third-party-licenses.mjs check
//       一覧を作れるかだけを見る（何も書かない）。作れない所を 1 行ずつ出し、あれば 1 で終わる。関門 ① の道具のテストが呼ぶ
//   node tools/third-party-licenses.mjs write <ファイル> [--app-version <版>]
//       一覧を書く。tools\dist\dist.ps1 が、インストーラーと zip に入れる THIRD-PARTY-LICENSES.txt を作るのに呼ぶ
//   node tools/third-party-licenses.mjs bundled --electron <Electron 版のリポジトリ>
//       Mermaid と KaTeX が束ねている npm の部品の一覧（apps/jade-gpui/assets/webview/NOTICE-bundled.txt）を作り直す。
//       同梱物を写し直したとき（apps/jade-gpui/assets/webview/README.md）に回す
//
// 一覧は 2 つの部分から成る。
//   1. Rust のクレート: cargo metadata から、jade-gpui の exe に入る物（ふつうの依存をたどった物。build・dev の依存と
//      手続きマクロは exe に入らないので除く）を拾い、クレートのフォルダーのライセンスのファイルを写す。
//      手で書く表は、クレートでない物（アイコン）だけ（EXTRAS）
//   2. npm の部品: mermaid.min.js と katex.js に束ねてある物。Electron 版の node_modules が要るので、作った物
//      （NOTICE-bundled.txt）をリポジトリに入れておく。頭に同梱物の指紋を書き、同梱物だけを写し直して
//      一覧を作り直していないときは、check が落ちる
//
// 止める物（check・write が 1 で終わる）:
//   - 知らないライセンスの名前（KNOWN に無い物）。人が見て、配れると分かってから KNOWN に足す
//   - ライセンスのファイルが無く、定型文でも代えられない物（MIT と Apache-2.0 だけは定型文で代える）
import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { existsSync, readFileSync, readdirSync, statSync, writeFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const root = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const APP = 'jade-gpui';
// 配るのは Windows の 64 ビット版だけ。ほかの OS 向けの依存は拾わない
const TARGET = 'x86_64-pc-windows-msvc';
const LICENSE_FILE = /^(LICEN[SC]E|COPYING|NOTICE|UNLICENSE|COPYRIGHT)/i;
// ライセンスの本文が入るファイル（NOTICE と COPYRIGHT は、表示だけで本文ではない）
const LICENSE_BODY = /^(LICEN[SC]E|COPYING|UNLICENSE)/i;
const BUNDLED = 'apps/jade-gpui/assets/webview/NOTICE-bundled.txt';
// NOTICE-bundled.txt の頭に指紋を書く同梱物。どれかが変われば、束ねている部品も変わっているかもしれない
const BUNDLED_INPUTS = ['mermaid.min.js', 'katex.js', 'katex/katex.min.css'];
const WEBVIEW = 'apps/jade-gpui/assets/webview';

// 中身を見て、配れると分かっているライセンス（SPDX の名前）
const KNOWN = new Set([
  'MIT', 'Apache-2.0', 'BSD-2-Clause', 'BSD-3-Clause', 'ISC', 'Zlib', 'Unicode-3.0', 'CC0-1.0', 'MPL-2.0', 'BSL-1.0',
  'Unlicense', '0BSD', 'MIT-0', 'LLVM-exception',
]);
// 著作権の表示を求めないライセンス。ファイルが無くても止めない
const NO_NOTICE = new Set(['CC0-1.0', 'Unlicense', '0BSD', 'MIT-0']);

// クレートでも npm の部品でもない物。ライセンスの文は、リポジトリの中のファイルを写す
const EXTRAS = [
  {
    name: 'Tabler Icons',
    version: '',
    license: 'MIT',
    source: 'https://github.com/tabler/tabler-icons',
    files: ['apps/jade-gpui/assets/LICENSE-tabler-icons'],
  },
];

const standardText = (id) => readFileSync(join(root, 'tools', 'third-party-texts', `${id}.txt`), 'utf8');
const tidy = (text) =>
  text.replace(/^﻿/, '').replace(/\r\n?/g, '\n').split('\n').map((l) => l.trimEnd()).join('\n').trim();
const byName = (a, b) => a.name.localeCompare(b.name, 'en') || a.version.localeCompare(b.version, 'en');

/** ライセンスの式（`MIT OR Apache-2.0`、`MIT/Apache-2.0`、`(A OR B) AND C`、`A WITH B`）から、名前を取り出す */
export function licenseIds(expr) {
  return String(expr ?? '').split(/\s+(?:OR|AND|WITH)\s+|[/()]/i).map((s) => s.trim()).filter(Boolean);
}

/**
 * cargo metadata の結果から、appName の exe に入る第三者のクレートを返す（名前の順）。
 * ふつうの依存だけをたどる。build・dev の依存と手続きマクロは、ビルドのときに動くだけで exe に入らない。
 * ワークスペースの物（このリポジトリで書いた物）は除く。vendor の物はワークスペースの外なので残る。
 */
export function linkedPackages(meta, appName) {
  const byId = new Map(meta.packages.map((p) => [p.id, p]));
  const nodes = new Map(meta.resolve.nodes.map((n) => [n.id, n]));
  const own = new Set(meta.workspace_members);
  const app = meta.packages.find((p) => p.name === appName && own.has(p.id));
  if (!app) throw new Error(`ワークスペースに ${appName} がありません`);
  const isProcMacro = (p) => p.targets.some((t) => t.kind.includes('proc-macro'));
  const seen = new Set([app.id]);
  const stack = [app.id];
  while (stack.length) {
    for (const d of nodes.get(stack.pop()).deps) {
      if (!d.dep_kinds.some((k) => k.kind === null)) continue;
      if (isProcMacro(byId.get(d.pkg)) || seen.has(d.pkg)) continue;
      seen.add(d.pkg);
      stack.push(d.pkg);
    }
  }
  return [...seen].filter((id) => !own.has(id)).map((id) => byId.get(id)).sort(byName);
}

/** フォルダーの直下の、ライセンスのファイルを読む。同じ名前のフォルダー（LICENSES など）は、1 段だけ中を読む */
export function licenseTexts(dir) {
  const texts = [];
  for (const name of readdirSync(dir).sort()) {
    if (!LICENSE_FILE.test(name)) continue;
    const path = join(dir, name);
    if (statSync(path).isDirectory()) {
      for (const inner of readdirSync(path).sort()) {
        if (statSync(join(path, inner)).isFile()) texts.push({ file: `${name}/${inner}`, text: tidy(readFileSync(join(path, inner), 'utf8')) });
      }
    } else {
      texts.push({ file: name, text: tidy(readFileSync(path, 'utf8')) });
    }
  }
  // シンボリックリンクだったファイルは、Windows に展開すると、指す先のパスだけの 1 行になる（sval_nested の
  // LICENSE-MIT が「../LICENSE-MIT」）。ライセンスの文ではないので、数えない
  return texts.filter((t) => t.text && !/^\.{1,2}\/\S+$/.test(t.text));
}

/**
 * 部品 1 つを、一覧に載せる形にする。ライセンスの名前を確かめ、ファイルが無ければ定型文で代える。
 * 入力: { name, version, license（式。無ければ ''）, source, holders（定型文に書く名前）, texts }
 * 戻り値: { component: { name, version, license, source, texts }, problems: 文の配列 }
 */
export function toComponent({ name, version, license, source, holders, texts }) {
  const problems = [];
  const label = `${name} ${version}`.trim();
  const ids = licenseIds(license);
  for (const id of ids) {
    if (!KNOWN.has(id)) problems.push(`${label}: 知らないライセンスです（${id}）。中身を見て、配れるなら KNOWN に足します`);
  }
  // ライセンスの式が無い物は、ファイルの文がライセンスそのもの。ファイルも無ければ、何で配ってよいか分からない
  if (!ids.length && !texts.length) problems.push(`${label}: ライセンスの式も、ライセンスのファイルもありません`);
  let all = texts;
  // ライセンスの本文のファイル（LICENSE・COPYING・UNLICENSE）が無ければ、定型文で代える。
  // NOTICE や COPYRIGHT だけがある物も、本文は無いので代える（そのファイルは、そのまま載せる）
  if (ids.length && !texts.some((t) => LICENSE_BODY.test(t.file))) {
    all = [...texts];
    const before = all.length;
    // 「A AND B」は、両方の文が要る。定型文で代えられない名前が混ざっていれば、止める
    const needsAll = /\sAND\s/i.test(license);
    const covered = (id) => id === 'MIT' || id === 'Apache-2.0' || id === 'LLVM-exception' || NO_NOTICE.has(id);
    if (needsAll && !ids.every(covered)) {
      problems.push(`${label}: ライセンスのファイルが無く、定型文でも代えられません（${license}）。文を EXTRAS の形で足します`);
    }
    if (ids.includes('MIT')) {
      all.push({ file: 'MIT（定型文。ライセンスのファイルが入っていない）', text: tidy(standardText('MIT').replace('{holders}', holders || `the ${name} authors`)) });
    }
    if (ids.includes('Apache-2.0')) {
      all.push({ file: 'Apache-2.0（定型文。ライセンスのファイルが入っていない）', text: tidy(standardText('Apache-2.0')) });
    }
    if (!needsAll && all.length === before && !ids.some((id) => NO_NOTICE.has(id))) {
      problems.push(`${label}: ライセンスのファイルが無く、定型文でも代えられません（${license}）。文を EXTRAS の形で足します`);
    }
  }
  return { component: { name, version, license: license || '（ライセンスのファイルを参照）', source: source || '', texts: all }, problems };
}

// 作者の欄の「名前 <メールアドレス>」から、名前だけを残す
const holdersOf = (authors) => authors.map((a) => String(a).replace(/\s*<[^>]*>/g, '').trim()).filter(Boolean).join(', ');

/** リポジトリの exe に入る Rust のクレートと EXTRAS を、一覧に載せる形で返す */
export function collectCrates(repo = root) {
  const out = execFileSync(
    'cargo',
    ['metadata', '--format-version', '1', '--locked', '--filter-platform', TARGET, '--manifest-path', join(repo, 'Cargo.toml')],
    { encoding: 'utf8', maxBuffer: 1 << 28, stdio: ['ignore', 'pipe', 'pipe'] },
  );
  const meta = JSON.parse(out);
  const app = meta.packages.find((p) => p.name === APP && meta.workspace_members.includes(p.id));
  const inputs = linkedPackages(meta, APP).map((p) => {
    const dir = dirname(p.manifest_path);
    const texts = licenseTexts(dir);
    // license-file が、名前の決まりに合わない所を指していることがある
    if (p.license_file && !texts.length && existsSync(join(dir, p.license_file))) {
      texts.push({ file: p.license_file, text: tidy(readFileSync(join(dir, p.license_file), 'utf8')) });
    }
    return {
      name: p.name,
      version: p.version,
      license: p.license || '',
      source: p.repository || p.homepage || `https://crates.io/crates/${p.name}`,
      holders: holdersOf(p.authors || []),
      texts,
    };
  });
  for (const e of EXTRAS) {
    inputs.push({ ...e, holders: '', texts: e.files.map((f) => ({ file: f.split('/').pop(), text: tidy(readFileSync(join(repo, f), 'utf8')) })) });
  }
  return { appVersion: app?.version ?? '', ...gather(inputs) };
}

function gather(inputs) {
  const components = [];
  const problems = [];
  for (const input of inputs) {
    const r = toComponent(input);
    components.push(r.component);
    problems.push(...r.problems);
  }
  return { components: components.sort(byName), problems };
}

// npm の作者の欄は、文字列か { name, email }
const npmHolder = (author) => (typeof author === 'string' ? holdersOf([author]) : author?.name || '');
function npmSource(pkg) {
  const repo = typeof pkg.repository === 'string' ? pkg.repository : pkg.repository?.url;
  const m = /github\.com[:/]([^/\s]+\/[^/\s#]+?)(?:\.git)?(?:#.*)?$/.exec(repo || '');
  return m ? `https://github.com/${m[1]}` : pkg.homepage || `https://www.npmjs.com/package/${pkg.name}`;
}

/**
 * node_modules から、roots（パッケージの名前）と、その dependencies をたどった先の部品を返す。
 * 束ねた物（mermaid.min.js）に入らない部品も混ざるが、載せすぎる分には困らない。
 */
export function npmComponents(nodeModules, roots) {
  // npm と同じ探し方: そのパッケージの node_modules、無ければ上のフォルダーの node_modules
  const find = (name, from) => {
    for (let d = from; ; d = dirname(d)) {
      const p = join(d, 'node_modules', name);
      if (existsSync(join(p, 'package.json'))) return p;
      if (dirname(d) === d) return null;
    }
  };
  const seen = new Map();
  const problems = [];
  const stack = roots.map((r) => join(nodeModules, r));
  while (stack.length) {
    const dir = stack.pop();
    const pkg = JSON.parse(readFileSync(join(dir, 'package.json'), 'utf8'));
    const key = `${pkg.name}@${pkg.version}`;
    if (seen.has(key)) continue;
    seen.set(key, {
      name: pkg.name,
      version: pkg.version,
      license: typeof pkg.license === 'string' ? pkg.license : '',
      source: npmSource(pkg),
      holders: npmHolder(pkg.author),
      texts: licenseTexts(dir),
    });
    for (const dep of Object.keys(pkg.dependencies || {})) {
      const p = find(dep, dir);
      if (p) stack.push(p);
      else problems.push(`${key}: 依存の ${dep} が node_modules にありません`);
    }
  }
  const g = gather([...seen.values()]);
  return { components: g.components, problems: [...problems, ...g.problems] };
}

/**
 * 部品の一覧を文にする。前に名前・版・ライセンス・出典の表、後ろにライセンスの文。
 * 同じ文（空白の違いは見ない）は 1 回だけ載せ、その文を使う部品の名前を上に並べる。
 */
export function render(components) {
  const lines = [];
  for (const c of components) {
    lines.push(`- ${`${c.name} ${c.version}`.trim()} | ${c.license}${c.source ? ` | ${c.source}` : ''}`);
  }
  const groups = new Map();
  for (const c of components) {
    for (const t of c.texts) {
      const key = t.text.replace(/\s+/g, ' ');
      if (!groups.has(key)) groups.set(key, { text: t.text, users: [] });
      groups.get(key).users.push(`${`${c.name} ${c.version}`.trim()}（${t.file}）`);
    }
  }
  const rule = '-'.repeat(78);
  for (const g of groups.values()) {
    lines.push('', rule, ...g.users, rule, '', g.text);
  }
  return `${lines.join('\n')}\n`;
}

const sha256 = (path) => createHash('sha256').update(readFileSync(path)).digest('hex');

/** NOTICE-bundled.txt の中身を作る。同梱物が Electron 版の物と違えば止める（版がずれた一覧を作らないため） */
export function bundledNotice(repo, electron) {
  const nm = join(electron, 'node_modules');
  const same = (ours, theirs) => readFileSync(join(repo, WEBVIEW, ours)).equals(readFileSync(join(nm, theirs)));
  if (!same('mermaid.min.js', 'mermaid/dist/mermaid.min.js') || !same('katex/katex.min.css', 'katex/dist/katex.min.css')) {
    throw new Error(`同梱物が ${nm} の物と違います。先に同梱物を写し直します（${WEBVIEW}/README.md）`);
  }
  const { components, problems } = npmComponents(nm, ['mermaid', 'katex']);
  const head = [
    '図（Mermaid）と式（KaTeX）の部品',
    '',
    'mermaid.min.js と katex.js に束ねてある npm の部品と、そのライセンスです。',
    'このファイルは tools/third-party-licenses.mjs bundled が作りました。手で直しません。',
    'KaTeX のフォントは、KaTeX と同じ配り方（KaTeX の LICENSE を付ける）で入れています。',
    '',
    ...BUNDLED_INPUTS.map((f) => `${f} sha256: ${sha256(join(repo, WEBVIEW, f))}`),
    '',
    `部品の数: ${components.length}`,
    '',
  ];
  return { text: `${head.join('\n')}\n${render(components)}`, problems };
}

/** NOTICE-bundled.txt が、今の同梱物から作った物かを見る。違う所を文で返す */
export function bundledProblems(repo = root) {
  const path = join(repo, BUNDLED);
  if (!existsSync(path)) return [`${BUNDLED} がありません。bundled で作ります`];
  const text = readFileSync(path, 'utf8');
  const problems = [];
  for (const f of BUNDLED_INPUTS) {
    const m = new RegExp(`^${f.replace(/[.\\/]/g, '\\$&')} sha256: ([0-9a-f]{64})$`, 'm').exec(text);
    if (!m) problems.push(`${BUNDLED} に ${f} の指紋がありません。bundled で作り直します`);
    else if (m[1] !== sha256(join(repo, WEBVIEW, f))) problems.push(`${f} が、${BUNDLED} を作ったときの物と違います。bundled で作り直します`);
  }
  return problems;
}

/** 配る物に入れる一覧（THIRD-PARTY-LICENSES.txt）の全文と、作れない所を返す */
export function fullNotice(repo = root, appVersion = '') {
  const crates = collectCrates(repo);
  const problems = [...crates.problems, ...bundledProblems(repo)];
  const bundled = existsSync(join(repo, BUNDLED)) ? tidy(readFileSync(join(repo, BUNDLED), 'utf8')) : '';
  const bar = '='.repeat(78);
  const text = [
    `Third-party software in Jade ${appVersion || crates.appVersion}`,
    '',
    'Jade includes the software below. The text of each license follows its entry.',
    'The license of Jade itself is in LICENSE.txt in the same folder.',
    'Part 1: Rust crates and icons. Part 2: Components for diagrams (Mermaid) and math (KaTeX).',
    '',
    `Jade ${appVersion || crates.appVersion} に入っている第三者のソフトウェア`,
    '',
    'Jade は、下のソフトウェアを含んでいます。それぞれのライセンスの文を、後ろに載せます。',
    'Jade 自身のライセンスは、同じフォルダーの LICENSE.txt にあります。',
    'この一覧は tools/third-party-licenses.mjs が作りました。',
    '',
    bar,
    `第 1 部 Rust のクレートとアイコン（${crates.components.length} 個）`,
    bar,
    '',
    render(crates.components),
    bar,
    '第 2 部 図（Mermaid）と式（KaTeX）の部品',
    bar,
    '',
    bundled,
    '',
  ].join('\n');
  return { text, problems, count: crates.components.length };
}

function report(problems) {
  for (const p of problems) console.error(p);
  if (problems.length) console.error(`第三者のライセンスの一覧を作れません（${problems.length} 件）`);
  return problems.length ? 1 : 0;
}

export function main(argv, repo = root) {
  const [cmd, ...rest] = argv;
  const opt = (name) => {
    const i = rest.indexOf(name);
    return i >= 0 ? rest[i + 1] : undefined;
  };
  if (cmd === 'check') {
    const { problems, count } = fullNotice(repo);
    if (!problems.length) console.log(`第三者のライセンスの一覧: 作れます（クレートとアイコン ${count} 個と、同梱物の部品）`);
    return report(problems);
  }
  if (cmd === 'write' && rest[0] && !rest[0].startsWith('--')) {
    const { text, problems } = fullNotice(repo, opt('--app-version'));
    if (report(problems)) return 1;
    writeFileSync(resolve(rest[0]), text);
    console.log(`書きました: ${resolve(rest[0])}`);
    return 0;
  }
  if (cmd === 'bundled' && opt('--electron')) {
    const { text, problems } = bundledNotice(repo, resolve(opt('--electron')));
    if (report(problems)) return 1;
    writeFileSync(join(repo, BUNDLED), text);
    console.log(`書きました: ${BUNDLED}`);
    return 0;
  }
  console.error('使い方: third-party-licenses.mjs check | write <ファイル> [--app-version <版>] | bundled --electron <Electron 版のリポジトリ>');
  return 2;
}

if (process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href) {
  try {
    process.exit(main(process.argv.slice(2)));
  } catch (e) {
    console.error(e.message);
    process.exit(1);
  }
}
