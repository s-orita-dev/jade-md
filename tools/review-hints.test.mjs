// review-hints.mjs（レビューの手がかりの一覧）が、待ちを足した差分とテストの無いコミットを一覧に出すかを確かめる
import test from 'node:test';
import assert from 'node:assert/strict';
import { parseDiff, waitHints, commitsWithoutTests } from './review-hints.mjs';

const DIFF = [
  'diff --git a/tools/e2e/cases/a.test.mjs b/tools/e2e/cases/a.test.mjs',
  '--- a/tools/e2e/cases/a.test.mjs',
  '+++ b/tools/e2e/cases/a.test.mjs',
  '@@ -10,2 +10,3 @@ describe',
  "-    await app.waitFor((s) => s.ok, { timeout: 5000 });",
  "-    assert.equal(x, X(1, 2));",
  "+    await app.waitFor((s) => s.ok, { timeout: 30000 });",
  '+    await sleep(500);',
  "+    it.skip('揺れる', () => {});",
  'diff --git a/apps/jade-gpui/src/x.rs b/apps/jade-gpui/src/x.rs',
  '--- a/apps/jade-gpui/src/x.rs',
  '+++ b/apps/jade-gpui/src/x.rs',
  '@@ -1,0 +2,2 @@',
  '+    #[ignore = "揺れる"]',
  '+    std::thread::sleep(Duration::from_millis(200));',
  'diff --git a/docs/a.md b/docs/a.md',
  '--- a/docs/a.md',
  '+++ b/docs/a.md',
  '@@ -1,0 +1,1 @@',
  '+timeout: 9000 の説明（文書はテストでないので出さない）',
].join('\n');

test('差分の足した行を、新しい方の行の番号で読む', () => {
  const rows = parseDiff(DIFF).filter((r) => r.file === 'tools/e2e/cases/a.test.mjs' && r.sign === '+');
  assert.deepEqual(rows.map((r) => r.line), [10, 11, 12]);
});

test('テストに足した待ちの延長・sleep・skip・ignore と、X と確かめの減りを一覧に出す。文書は出さない', () => {
  const hints = waitHints(parseDiff(DIFF));
  const got = hints.map((h) => `${h.where} ${h.kind}`);
  assert.deepEqual(got, [
    'tools/e2e/cases/a.test.mjs:10 待ちの時間',
    'tools/e2e/cases/a.test.mjs:11 sleep',
    'tools/e2e/cases/a.test.mjs:12 飛ばし',
    'apps/jade-gpui/src/x.rs:2 飛ばし',
    'apps/jade-gpui/src/x.rs:3 待ちの時間',
    'tools/e2e/cases/a.test.mjs X の外し',
    'tools/e2e/cases/a.test.mjs 確かめの減り',
  ]);
});

test('本体のコードを変えてテストを変えていないコミットだけを出す（文書だけ・道具だけ・テストも変えた物は出さない）', () => {
  const commits = [
    { sha: 'a1', subject: 'コードだけ', files: ['apps/jade-gpui/src/app/mod.rs'], rsTestLines: 0 },
    { sha: 'b2', subject: '単体テストも足した', files: ['crates/jade-core/src/tags.rs'], rsTestLines: 1 },
    { sha: 'c3', subject: 'E2E も足した', files: ['apps/jade-gpui/src/app/mod.rs', 'tools/e2e/cases/a.test.mjs'], rsTestLines: 0 },
    { sha: 'd4', subject: '文書だけ', files: ['docs/regressions.md'], rsTestLines: 0 },
    { sha: 'e5', subject: '道具だけ', files: ['tools/gate.ps1'], rsTestLines: 0 },
    { sha: 'f6', subject: 'GPUI だけ', files: ['vendor/gpui/src/window.rs'], rsTestLines: 0 },
  ];
  assert.deepEqual(commitsWithoutTests(commits).map((c) => c.sha), ['a1', 'f6']);
});

// ファイルごと消したテストも、確かめの減りに数える（2026-12-22。形を 1 つにしたときに shape・text-ink・accent・block-cut の
//   E2E をファイルごと消し、形と関係の無い検査も消えたのに、一覧に出なかった。消したファイルの名前が差分の --- の行にしか無いため）
test('ファイルごと消したテストのファイルを、確かめの減りに名前付きで出す', () => {
  const diff = [
    'diff --git a/tools/e2e/cases/gone.test.mjs b/tools/e2e/cases/gone.test.mjs',
    'deleted file mode 100644',
    'index 1234567..0000000',
    '--- a/tools/e2e/cases/gone.test.mjs',
    '+++ /dev/null',
    '@@ -1,3 +0,0 @@',
    "-it('a', () => {",
    '-  assert.equal(1, 1);',
    '-});',
  ].join('\n');
  const rows = parseDiff(diff);
  assert.deepEqual(rows.map((r) => r.file), Array(3).fill('tools/e2e/cases/gone.test.mjs'));
  const hints = waitHints(rows).filter((h) => h.kind === '確かめの減り');
  assert.deepEqual(hints, [{ where: 'tools/e2e/cases/gone.test.mjs', kind: '確かめの減り', text: '1 個減った（消した 1・足した 0。ファイルごと消した）' }]);
});
