// SignPath の artifact configuration（tools/dist/signpath/*.xml）が、ワークフロー（.github/workflows/release.yml）と、
// 署名する物の中身（exe の版の情報は apps/jade-gpui/build.rs、インストーラーは tools/dist/installer.json）と食い違わないかを見る。
// SignPath の側の設定は画面に貼る物なので、食い違うと、CI で署名を頼んだ時に初めて断られる。ここで先に止める。
import test from 'node:test';
import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const read = (p) => readFileSync(join(root, p), 'utf8');
// 設定の XML から、コメントと XML 宣言を除いた物（コメントにした要素を、有る物として数えないように。2026-12-13 のレビュー）
const config = (slug) =>
  read(`tools/dist/signpath/${slug}.xml`)
    .replace(/<!--[\s\S]*?-->/g, '')
    .replace(/<\?xml[^>]*\?>/, '');
// タグの開け閉めが合っているか（閉じ忘れ・閉じ違いがあれば、その場所を返す。合っていれば null）
function unbalanced(xml) {
  const stack = [];
  for (const m of xml.matchAll(/<(\/?)([a-z-]+)\b[^>]*?(\/?)>/g)) {
    const [, close, name, self] = m;
    if (self) continue;
    if (!close) stack.push(name);
    else if (stack.pop() !== name) return `</${name}> の前に閉じていない要素がある`;
  }
  return stack.length ? `<${stack.at(-1)}> が閉じていない` : null;
}
const workflow = read('.github/workflows/release.yml');
const installer = JSON.parse(read('tools/dist/installer.json'));
const buildRs = read('apps/jade-gpui/build.rs');

// ワークフローの SignPath のステップを 1 つずつ切り出す（次の「- name:」の手前まで）
const signSteps = workflow
  .split(/\n(?=\s*- name: )/)
  .filter((s) => s.includes('signpath/github-action-submit-signing-request'));
const slugOf = (step) => step.match(/artifact-configuration-slug:\s*(\S+)/)?.[1];

// 署名する物ごとの、中身の製品名
const productName = {
  exe: buildRs.match(/VALUE "ProductName", "([^"]*)"/)?.[1],
  installer: installer.productName,
};

test('ワークフローの署名は exe と installer の 2 つ', () => {
  assert.deepEqual(signSteps.map(slugOf), ['exe', 'installer']);
});

for (const step of signSteps) {
  const slug = slugOf(step);
  const file = `tools/dist/signpath/${slug}.xml`;

  test(`${slug}: 署名のステップが版を parameters で渡す（product-version の制限に使う）`, () => {
    assert.match(
      step,
      /parameters:\s*\|\s*\n\s*version:\s*"\$\{\{\s*steps\.ver\.outputs\.version\s*\}\}"/,
      'SignPath の設定は product-version="${version}" で版を確かめる。渡さないと署名を断られる',
    );
  });

  test(`${slug}: 設定のファイルがあり、形が SignPath の v1`, () => {
    assert.ok(existsSync(join(root, file)), `${file} が無い（SignPath の画面に貼る中身を、リポジトリに置く）`);
    const xml = config(slug);
    assert.equal(unbalanced(xml), null);
    assert.match(xml, /^\s*<artifact-configuration xmlns="http:\/\/signpath\.io\/artifact-configuration\/v1">/);
    assert.match(xml, /<parameter name="version" required="true" \/>/);
    // upload-artifact は zip で上げるので、根は zip-file（docs.signpath.io の GitHub の頁）
    assert.match(xml, /<\/parameters>\s*<zip-file>/);
  });

  test(`${slug}: 署名する物すべてに、署名の指示と、中身と同じ製品名・版の制限が付いている（制限は SignPath Foundation の条件）`, () => {
    const peFiles = [...config(slug).matchAll(/<pe-file\b([^>]*)>([\s\S]*?)<\/pe-file>/g)];
    assert.ok(peFiles.length > 0, '署名する pe-file が無い');
    for (const [, attrs, body] of peFiles) {
      assert.ok(productName[slug], `${slug} の中身の製品名が読めない`);
      assert.match(attrs, new RegExp(`product-name="${productName[slug]}"`), `中身の製品名は ${productName[slug]}`);
      assert.match(attrs, /product-version="\$\{version\}"/);
      // 署名の指示が無いと、SignPath は何もせずに返す（制限だけ付いて、署名されない）
      assert.match(body, /<authenticode-sign\b[^>]*\/>/, 'pe-file の中に <authenticode-sign /> が無い');
    }
  });

  test(`${slug}: 署名して戻った物が Valid かを、ワークフローが確かめる`, () => {
    // 署名されずに戻っても、SignPath の段は成功で終わる。戻った場所の物を、Get-AuthenticodeSignature で見る（2026-12-13 のレビュー）
    const out = step.match(/output-artifact-directory:\s*\$\{\{\s*runner\.temp\s*\}\}\/(\S+)/)?.[1];
    assert.ok(out, '署名した物を受け取る場所（output-artifact-directory）が読めない');
    const checks = workflow
      .split(/\n(?=\s*- name: )/)
      .filter((s) => s.includes('Get-AuthenticodeSignature') && s.includes(out) && /-ne 'Valid'/.test(s));
    assert.ok(checks.length > 0, `${out} の署名が Valid かを見るステップが無い`);
  });
}

test('exe: 署名するのは stage の Jade.exe（build.rs の OriginalFilename と同じ名前）', () => {
  const name = buildRs.match(/VALUE "OriginalFilename", "([^"]*)"/)?.[1];
  assert.match(config('exe'), new RegExp(`<pe-file path="${name.replace('.', '\\.')}"`));
});

test('installer: 署名する名前が installer.json の NSIS の artifactName と同じ', () => {
  // ${productName}-Setup-${version}.${ext} → Jade-Setup-${version}.exe（${version} は SignPath の parameter のまま残す）
  const want = installer.nsis.artifactName.replace('${productName}', installer.productName).replace('${ext}', 'exe');
  const got = config('installer').match(/<pe-file path="([^"]*)"/)?.[1];
  assert.equal(got, want);
});
