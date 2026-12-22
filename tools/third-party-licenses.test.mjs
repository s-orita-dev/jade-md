// tools/third-party-licenses.mjs のテスト。
//   node --test tools/third-party-licenses.test.mjs
import assert from 'node:assert/strict';
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';
import {
  bundledProblems, fullNotice, licenseIds, licenseTexts, linkedPackages, npmComponents, render, toComponent,
} from './third-party-licenses.mjs';

const repo = resolve(dirname(fileURLToPath(import.meta.url)), '..');

// 終わりに消える一時フォルダー（関門は、%TEMP% に物が残ると落ちる）
function tempDir(t) {
  const dir = mkdtempSync(join(tmpdir(), 'jade-third-party-'));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  return dir;
}

function tree(dir, files) {
  for (const [name, text] of Object.entries(files)) {
    mkdirSync(dirname(join(dir, name)), { recursive: true });
    writeFileSync(join(dir, name), text);
  }
}

// cargo metadata の形の、小さな依存の木を作る
function fakeMeta(packages, edges) {
  const pkg = (name, kind = 'lib') => ({ id: name, name, version: '1.0.0', targets: [{ kind: [kind] }] });
  return {
    packages: packages.map((p) => (typeof p === 'string' ? pkg(p) : pkg(p.name, p.kind))),
    workspace_members: ['jade-gpui', 'jade-core'],
    resolve: {
      nodes: packages.map((p) => {
        const name = typeof p === 'string' ? p : p.name;
        return { id: name, deps: (edges[name] || []).map(([to, kind = null]) => ({ pkg: to, dep_kinds: [{ kind }] })) };
      }),
    },
  };
}

test('ライセンスの式から、名前を取り出す', () => {
  assert.deepEqual(licenseIds('MIT OR Apache-2.0'), ['MIT', 'Apache-2.0']);
  assert.deepEqual(licenseIds('MIT/Apache-2.0'), ['MIT', 'Apache-2.0']);
  assert.deepEqual(licenseIds('MIT / Apache-2.0'), ['MIT', 'Apache-2.0']);
  assert.deepEqual(licenseIds('(MIT OR Apache-2.0) AND Unicode-3.0'), ['MIT', 'Apache-2.0', 'Unicode-3.0']);
  assert.deepEqual(licenseIds('Apache-2.0 WITH LLVM-exception OR MIT'), ['Apache-2.0', 'LLVM-exception', 'MIT']);
  assert.deepEqual(licenseIds(''), []);
  assert.deepEqual(licenseIds(undefined), []);
});

test('exe に入るクレートだけを拾う（build・dev の依存、手続きマクロ、ワークスペースの物は除く）', () => {
  const meta = fakeMeta(
    ['jade-gpui', 'jade-core', 'used', 'deep', 'build-only', 'dev-only', { name: 'macro', kind: 'proc-macro' }, 'macro-dep', 'unrelated'],
    {
      'jade-gpui': [['jade-core'], ['used'], ['build-only', 'build'], ['dev-only', 'dev'], ['macro']],
      'jade-core': [['deep']],
      macro: [['macro-dep']],
    },
  );
  assert.deepEqual(linkedPackages(meta, 'jade-gpui').map((p) => p.name), ['deep', 'used']);
});

test('同じクレートが build とふつうの両方の依存なら、拾う', () => {
  const meta = fakeMeta(['jade-gpui', 'jade-core', 'both'], { 'jade-gpui': [['both', 'build']], 'jade-core': [['both']] });
  meta.resolve.nodes[0].deps.push({ pkg: 'jade-core', dep_kinds: [{ kind: null }] });
  assert.deepEqual(linkedPackages(meta, 'jade-gpui').map((p) => p.name), ['both']);
});

test('ワークスペースにアプリが無ければ、止まる', () => {
  assert.throws(() => linkedPackages(fakeMeta(['jade-core'], {}), 'jade-gpui'), /jade-gpui/);
});

test('ライセンスのファイルを読む（同じ名前のフォルダーは 1 段だけ中を読み、改行と行末の空白をそろえる）', (t) => {
  const dir = tempDir(t);
  tree(dir, {
    'LICENSE-MIT': '﻿MIT の文  \r\n2 行目\r\n\r\n',
    'license.md': '小文字の名前',
    'COPYING': '   ',
    // シンボリックリンクだったファイル（指す先のパスだけの 1 行）は、文として数えない
    'LICENSE-APACHE': '../LICENSE-APACHE\n',
    'LICENSES/BSD.txt': 'フォルダーの中',
    'LICENSES/deep/skip.txt': '2 段目は読まない',
    'README.md': '関係の無い物',
    'src/LICENSE': '下のフォルダーは読まない',
  });
  assert.deepEqual(licenseTexts(dir), [
    { file: 'LICENSE-MIT', text: 'MIT の文\n2 行目' },
    { file: 'LICENSES/BSD.txt', text: 'フォルダーの中' },
    { file: 'license.md', text: '小文字の名前' },
  ]);
});

const base = { name: 'x', version: '1.0.0', source: 'https://example.com/x', holders: '', texts: [] };

test('知らないライセンスの名前は、止める', () => {
  const r = toComponent({ ...base, license: 'MIT OR GPL-3.0-only', texts: [{ file: 'LICENSE', text: '文' }] });
  assert.equal(r.problems.length, 1);
  assert.match(r.problems[0], /x 1\.0\.0.*GPL-3\.0-only/);
});

test('ライセンスのファイルがあれば、そのまま載せる', () => {
  const texts = [{ file: 'LICENSE', text: '文' }];
  const r = toComponent({ ...base, license: 'BSD-3-Clause', texts });
  assert.deepEqual(r.problems, []);
  assert.deepEqual(r.component, { name: 'x', version: '1.0.0', license: 'BSD-3-Clause', source: 'https://example.com/x', texts });
});

test('ファイルの無い MIT と Apache-2.0 は、定型文で代える（MIT には作者の名前を入れる）', () => {
  const r = toComponent({ ...base, license: 'MIT OR Apache-2.0', holders: 'Taro Yamada' });
  assert.deepEqual(r.problems, []);
  assert.equal(r.component.texts.length, 2);
  assert.match(r.component.texts[0].text, /^MIT License\n\nCopyright \(c\) Taro Yamada\n\nPermission is hereby granted/);
  assert.match(r.component.texts[1].text, /Apache License\s+Version 2\.0, January 2004/);
  assert.match(r.component.texts[1].text, /END OF TERMS AND CONDITIONS$/);
});

test('作者の名前が無い MIT は、「the 名前 authors」と書く', () => {
  const r = toComponent({ ...base, license: 'MIT' });
  assert.match(r.component.texts[0].text, /Copyright \(c\) the x authors\n/);
});

test('表示を求めないライセンスは、ファイルが無くても止めない', () => {
  const r = toComponent({ ...base, license: 'CC0-1.0' });
  assert.deepEqual(r.problems, []);
  assert.deepEqual(r.component.texts, []);
});

test('ファイルが無く、定型文でも代えられない物は、止める', () => {
  const r = toComponent({ ...base, license: 'BSD-3-Clause' });
  assert.equal(r.problems.length, 1);
  assert.match(r.problems[0], /x 1\.0\.0.*BSD-3-Clause/);
});

test('NOTICE だけがある物は、NOTICE を載せたうえで、本文を定型文で代える', () => {
  const r = toComponent({ ...base, license: 'Apache-2.0', texts: [{ file: 'NOTICE', text: '表示' }] });
  assert.deepEqual(r.problems, []);
  assert.deepEqual(r.component.texts.map((t) => t.file), ['NOTICE', 'Apache-2.0（定型文。ライセンスのファイルが入っていない）']);
  // 本文を定型文で代えられない物は、NOTICE があっても止める
  assert.equal(toComponent({ ...base, license: 'BSD-3-Clause', texts: [{ file: 'NOTICE', text: '表示' }] }).problems.length, 1);
});

test('「A AND B」でファイルが無い物は、どちらかを定型文で代えられなければ止める', () => {
  const r = toComponent({ ...base, license: 'MIT AND BSD-3-Clause' });
  assert.equal(r.problems.length, 1);
  assert.match(r.problems[0], /MIT AND BSD-3-Clause/);
  const both = toComponent({ ...base, license: 'Apache-2.0 AND MIT' });
  assert.deepEqual(both.problems, []);
  assert.equal(both.component.texts.length, 2);
  // 「A OR B」は、どちらかで配れるので、代えられる方の文だけで足りる
  assert.deepEqual(toComponent({ ...base, license: 'MIT OR BSD-3-Clause' }).problems, []);
});

test('ライセンスの式が無い物は、ファイルがあれば載せ、無ければ止める', () => {
  const ok = toComponent({ ...base, license: '', texts: [{ file: 'LICENSE', text: '文' }] });
  assert.deepEqual(ok.problems, []);
  assert.equal(ok.component.license, '（ライセンスのファイルを参照）');
  assert.equal(toComponent({ ...base, license: '' }).problems.length, 1);
});

test('同じ文は 1 回だけ載せ、使う部品の名前を並べる', () => {
  const text = render([
    { name: 'a', version: '1.0.0', license: 'MIT', source: 'https://example.com/a', texts: [{ file: 'LICENSE', text: '同じ\n文' }] },
    { name: 'b', version: '2.0.0', license: 'MIT', source: '', texts: [{ file: 'LICENSE-MIT', text: '同じ  文' }, { file: 'NOTICE', text: '別の文' }] },
  ]);
  assert.match(text, /^- a 1\.0\.0 \| MIT \| https:\/\/example\.com\/a\n- b 2\.0\.0 \| MIT\n/);
  assert.equal(text.split('同じ').length - 1, 1);
  assert.match(text, /a 1\.0\.0（LICENSE）\nb 2\.0\.0（LICENSE-MIT）\n-+\n\n同じ\n文\n/);
  assert.match(text, /b 2\.0\.0（NOTICE）\n-+\n\n別の文\n$/);
});

test('npm の部品は、dependencies をたどって拾う（devDependencies は拾わない）', (t) => {
  const nm = join(tempDir(t), 'node_modules');
  const pkg = (o) => JSON.stringify(o);
  tree(nm, {
    'top/package.json': pkg({ name: 'top', version: '1.0.0', license: 'MIT', author: 'Taro <taro@example.com>', dependencies: { mid: '*', '@scope/leaf': '*' }, devDependencies: { dev: '*' } }),
    'top/LICENSE': 'top の文',
    // 入れ子の node_modules にある物を先に見つける
    'top/node_modules/mid/package.json': pkg({ name: 'mid', version: '2.0.0', license: 'ISC', repository: { url: 'git+https://github.com/example/mid.git' }, dependencies: { '@scope/leaf': '*' } }),
    'top/node_modules/mid/LICENSE.md': 'mid の文',
    'mid/package.json': pkg({ name: 'mid', version: '9.9.9', license: 'ISC' }),
    '@scope/leaf/package.json': pkg({ name: '@scope/leaf', version: '3.0.0', license: 'MIT', author: { name: 'Hanako' } }),
    'dev/package.json': pkg({ name: 'dev', version: '1.0.0', license: 'MIT' }),
    'dev/LICENSE': 'dev の文',
  });
  const { components, problems } = npmComponents(nm, ['top']);
  assert.deepEqual(problems, []);
  assert.deepEqual(components.map((c) => `${c.name} ${c.version} ${c.source}`), [
    '@scope/leaf 3.0.0 https://www.npmjs.com/package/@scope/leaf',
    'mid 2.0.0 https://github.com/example/mid',
    'top 1.0.0 https://www.npmjs.com/package/top',
  ]);
  // ファイルの無い MIT は、定型文に作者の名前だけを入れる（メールアドレスは載せない）
  assert.match(components[0].texts[0].text, /Copyright \(c\) Hanako\n/);
  assert.equal(components[2].texts[0].text, 'top の文');
});

test('npm の依存が node_modules に無ければ、知らせる', (t) => {
  const nm = join(tempDir(t), 'node_modules');
  tree(nm, { 'top/package.json': JSON.stringify({ name: 'top', version: '1.0.0', license: 'MIT', dependencies: { gone: '*' } }) });
  assert.match(npmComponents(nm, ['top']).problems.join('\n'), /top@1\.0\.0: 依存の gone/);
});

test('同梱物を写し直して一覧を作り直していなければ、知らせる', (t) => {
  const dir = tempDir(t);
  const webview = 'apps/jade-gpui/assets/webview';
  assert.match(bundledProblems(dir).join('\n'), /NOTICE-bundled\.txt がありません/);
  for (const f of ['mermaid.min.js', 'katex.js', 'katex/katex.min.css', 'NOTICE-bundled.txt']) {
    tree(dir, { [`${webview}/${f}`]: readFileSync(join(repo, webview, f)) });
  }
  assert.deepEqual(bundledProblems(dir), []);
  writeFileSync(join(dir, webview, 'katex.js'), '写し直した物');
  const problems = bundledProblems(dir);
  assert.equal(problems.length, 1);
  assert.match(problems[0], /^katex\.js が、/);
});

test('このリポジトリの一覧を、止まらずに作れる', () => {
  const { text, problems, count } = fullNotice(repo, '9.9.9');
  assert.deepEqual(problems, []);
  assert.ok(count > 100, `クレートが少なすぎます（${count}）`);
  assert.match(text, /^Third-party software in Jade 9\.9\.9\n[\s\S]*?\nJade 9\.9\.9 に入っている第三者のソフトウェア\n/);
  // exe に入る物が載っている（GPUI は vendor の物、Mermaid と KaTeX は同梱物、アイコンは手で書いた表）
  for (const line of [/^- gpui \d/m, /^- resvg \d/m, /^- Tabler Icons \| MIT/m, /^- mermaid \d/m, /^- katex \d/m]) assert.match(text, line);
  // このリポジトリで書いた物と、exe に入らない物は載せない
  for (const line of [/^- jade-gpui /m, /^- jade-core /m, /^- jade-napi /m]) assert.doesNotMatch(text, line);
  // どのクレートがどこにあるか（この PC のフォルダー）は載せない
  assert.doesNotMatch(text, /[\\/]\.cargo[\\/]|registry[\\/]src/);
});
