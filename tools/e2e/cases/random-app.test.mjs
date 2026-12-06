// アプリ全体の無作為の操作（Electron 版の test/soak/run.js の書き起こし。docs/parity-random.md）。
//   操作と約束は tools/e2e/random/app.mjs。ここでは短く回す（関門 ②）。長く回すときは tools/e2e/random/run.mjs app。
//   種は決まった値（GATE_SEED。コミットが同じなら同じ並び）。時刻の種で長く探すのは tools/e2e/random/run.mjs app・soak.ps1。
//   失敗したら、出た種を JADE_RANDOM_SEED に渡すと、同じ並びをやり直せる。JADE_RANDOM_STEPS で操作の回数を変えられる。
//   80 回では、メモリの確かめ（40 回ごとに測り 3 回目から比べる）は効かない。メモリは長く回す道具でだけ見る
import assert from 'node:assert/strict';
import { describe, it, before, withApp, known, X, waitUntil } from '../lib.mjs';
import { runSoak, soakReport, launchSoakApp, stallSummary } from '../random/app.mjs';
import { seedFrom } from '../random/rng.mjs';

const GATE_SEED = 20261130;

describe('無作為な操作の並び（アプリ全体）', () => {
  // 起動は before で済ませ、ケースの時間（120 秒）に起動の待ちを入れない
  let app = null;
  before(async () => {
    app = await launchSoakApp();
  });

  // 関門 ② の分の重さ: 80 回で、空いた PC で 30 秒ほど、混んだ PC で 75 秒ほど（2026-11-30 の実測）。ケースの時間切れは、
  //   混んだ回の 3 倍より長い 300 秒にする（run.mjs の既定の 120 秒より長い。このケースだけ）。待ちは延ばさない。
  //   さらに、時間切れの 30 秒前で操作をやめ、種と何回目まで進んだかを NG の文に入れる（時間切れの NG には、種も進み具合も出ないため）
  const CASE_TIMEOUT_MS = 300_000;
  it('（jade-rs）無作為な操作の並び（アプリ全体）: 書いた内容が失われず、落ちず、何も押していないときに途中の状態が残らない', { timeout: CASE_TIMEOUT_MS }, async () => {
    const seed = process.env.JADE_RANDOM_SEED ? seedFrom('JADE_RANDOM_SEED') : GATE_SEED;
    const steps = Number(process.env.JADE_RANDOM_STEPS) || 80;
    const deadline = Date.now() + CASE_TIMEOUT_MS - 30_000;
    const res = await runSoak({ app, seed, steps, until: () => Date.now() < deadline });
    // 操作の種類ごとの、画面のスレッドの止まりの最大（上限を超えたら、runSoak の中で破れにする）
    console.log(`止まりの最大（ms）: ${stallSummary(res.soak)}`);
    const rerun = `JADE_RANDOM_SEED=${seed} JADE_RANDOM_STEPS=${steps}`;
    const failure = res.ok ? null : soakReport(res, rerun);
    assert.equal(failure, X(null, 'わざと外した期待'), `種 ${seed} から ${steps} 回`);
    // 時間内に終わらなかった（破れではない）。種と進み具合を NG の文に入れる
    const done = res.soak.ops.length;
    assert.ok(done >= steps, `時間内に ${steps} 回を終えられなかった（種 ${seed}、${done} 回目まで。${rerun} でやり直せる）`);
  });
});

// 遅いディスク（読み書きのたびに 0〜500ms のばらつく遅れ。R162）で、短く回す。保存・画面の状態・履歴の版を、画面のスレッドの
//   外で書くので、書いている間に次の操作が来る。「書いた内容が失われない」「止まりが上限を超えない」が破れないこと。
//   関門の時間を延ばしすぎないよう、ふつうの回しより短い 30 回（長く回すときは、JADE_E2E_SLOW_DISK_MS を付けて run.mjs app）
describe('無作為な操作の並び（アプリ全体・遅いディスク）', () => {
  let app = null;
  before(async () => {
    app = await launchSoakApp({ JADE_E2E_SLOW_DISK_MS: '0-500' });
  });

  const CASE_TIMEOUT_MS = 300_000;
  it('（jade-rs）遅いディスクでも、書いた内容が失われず、画面が止まらない', { timeout: CASE_TIMEOUT_MS }, async () => {
    const seed = process.env.JADE_RANDOM_SEED ? seedFrom('JADE_RANDOM_SEED') : GATE_SEED;
    const steps = Number(process.env.JADE_RANDOM_STEPS) || 30;
    const deadline = Date.now() + CASE_TIMEOUT_MS - 30_000;
    const res = await runSoak({ app, seed, steps, until: () => Date.now() < deadline });
    console.log(`止まりの最大（ms。遅いディスク）: ${stallSummary(res.soak)}`);
    const rerun = `JADE_E2E_SLOW_DISK_MS=0-500 JADE_RANDOM_SEED=${seed} JADE_RANDOM_STEPS=${steps}`;
    const failure = res.ok ? null : soakReport(res, rerun);
    assert.equal(failure, X(null, 'わざと外した期待'), `遅いディスクで、種 ${seed} から ${steps} 回`);
    const done = res.soak.ops.length;
    assert.ok(done >= steps, `時間内に ${steps} 回を終えられなかった（種 ${seed}、${done} 回目まで。${rerun} でやり直せる）`);
  });
});

describe('無作為な操作の並び（アプリ全体・台本が避けている作り）', () => {
  // 無作為の操作は、名前を変える前に保存する（未保存だと断られて止まるため）。その分、断る作りを無作為の操作では見なくなったので、
  //   ここで 1 回だけ確かめる（app/rename.rs の rename_memo。jade-rs の作り。Electron 版のパレットにはこのコマンドが無い）
  it('（jade-rs）未保存のメモは、パレットの名前の変更で断りの文を出し、名前もファイルも変えない', () =>
    withApp({ files: { 'a.md': '# a\n本文\n' } }, async (app) => {
      await app.quickOpen('a', 'vault/a.md');
      await app.select(0);
      await app.type('未保存');
      await app.command('このメモの名前を変更');
      await app.key('Ctrl+A');
      await app.type('改名');
      await app.key('Enter');
      // 断りの文は名前の欄の下に描く（状態には出ていない）。描いた字は、同じ字の 2 回目を 1 組にまとめて描くので、文を組み立てると
      //   重なる字が抜ける。重なる字の無い部分（「変更があります」「名前を変え」）で探す
      const shown = async () => {
        const [w, h] = (await app.state()).viewport;
        const p = await app.painted({ x: 0, y: 0, w, h });
        const rows = new Map();
        for (const g of p.glyphs.filter((g) => g.font?.text)) {
          const y = Math.round(g.bounds[1] / 4);
          rows.set(y, [...(rows.get(y) ?? []), g]);
        }
        return [...rows.values()].map((r) => r.sort((a, b) => a.bounds[0] - b.bounds[0]).map((g) => g.font.text).join(''));
      };
      await waitUntil(async () => (await shown()).some((l) => l.includes('変更があります') && l.includes('名前を変え')), { message: '断りの文（保存していない変更があります。保存してから名前を変えてください）が出ない' });
      const s = await app.state();
      assert.equal(s.doc.file, X('vault/a.md', 'vault/改名.md'), '名前が変わった');
      assert.ok(app.exists('a.md') && !app.exists('改名.md'), 'ファイルの名前が変わった');
      assert.ok(s.doc.dirty && s.doc.text.startsWith('未保存'), '未保存の本文が変わった');
    }));
});

// 再起動する例のテストは、アプリを 2 回起動する。混んだ PC では起動だけで 1 回 60 秒近くかかることがあり（起動の待ちの上限）、
// 2026-11-30 に 120 秒の時間切れになった。待ちは延ばさず、ケースの時間切れを 300 秒にする
const RESTART_CASE_TIMEOUT_MS = 300_000;

describe('無作為な操作の並び（アプリ全体・見つけた不具合）', () => {
  // 無作為の操作が見つけた不具合（種 7 の 452 回目。R123。2026-12-01）: 右のペインのタブが全部未保存だと、再起動で全部左へ移り、
  //   分割が消えた。下書きを戻すときに今のペイン（左）でタブを開き、右のペインを開き直すときには「もう開いている」として飛ばしたため
  it('（jade-rs）分割した右のペインのタブが全部未保存でも、再起動で分割と右のタブが戻る', { timeout: RESTART_CASE_TIMEOUT_MS }, () =>
    withApp({ files: { 'a.md': '# a\n', 'b.md': '# b\n' }, prefs: { previewTabs: false } }, async (app) => {
      await app.quickOpen('a', 'vault/a.md');
      await app.key('Ctrl+' + String.fromCharCode(92));
      await app.quickOpen('b', 'vault/b.md');
      await app.select(0);
      await app.type('未保存');
      await app.waitFor((s) => s.active_left === false && JSON.stringify(s.other_tabs) === '["vault/a.md"]' && JSON.stringify(s.tabs.map((t) => [t.file, t.dirty])) === '[["vault/b.md",true]]', { message: '前提: 左に a、右に未保存の b だけ' });
      await app.restart();
      await app.waitFor((s) => s.ready && s.other_tabs !== null && [...(s.other_tabs ?? []), ...s.tabs.map((t) => t.file)].includes('vault/b.md'), { timeout: 8000, message: '再起動で分割が消えた' });
      const s = await app.state();
      const right = s.active_left ? s.other_tabs : s.tabs.map((t) => t.file);
      assert.deepEqual(right, ['vault/b.md'], '右のペインに未保存の b が戻らない');
      const b = s.tabs.find((t) => t.file === 'vault/b.md');
      if (b) assert.ok(b.dirty, '戻した b が未保存でない');
    }),
  );

  // 無作為の操作が見つけた不具合（種 2 の 1248 回目。2026-11-30）を、縮めて例のテストに写したもの
  it(
    '（jade-rs）分割した右のペインの未保存のタブは、再起動しても右のペインに戻る',
    { timeout: RESTART_CASE_TIMEOUT_MS },
    () =>
      withApp({ files: { 'a.md': '# a\n', 'b.md': '# b\n', 'c.md': '# c\n' }, prefs: { previewTabs: false } }, async (app) => {
        await app.quickOpen('a', 'vault/a.md');
        await app.key('Ctrl+\\');
        await app.quickOpen('b', 'vault/b.md');
        await app.quickOpen('c', 'vault/c.md');
        await app.select(0);
        await app.type('未保存');
        await app.waitFor((s) => s.active_left === false && JSON.stringify(s.other_tabs) === '["vault/a.md"]' && s.tabs.some((t) => t.file === 'vault/c.md' && t.dirty), { message: '前提: 右のペインに b・未保存の c' });
        await app.restart();
        await app.waitFor((s) => s.ready && JSON.stringify(s.other_tabs) === '["vault/a.md"]' && JSON.stringify(s.tabs.map((t) => t.file)) === '["vault/b.md","vault/c.md"]', { timeout: 8000, message: '未保存のタブが右のペインに戻らない' });
      }),
  );

  // 無作為の操作が見つけた不具合（種 21 の 356 回目・種 22 の 170 回目。2026-11-30）を、縮めて例のテストに写したもの
  it(
    '（jade-rs）右のペインを操作中に分割を閉じてから再起動しても、選んでいるタブが変わらない',
    { timeout: RESTART_CASE_TIMEOUT_MS },
    known('右のペインを操作中に「分割を閉じる」と、画面では左のペインで選んでいたタブを選ぶが、覚える選択は右のペインのまま残り、再起動の後に右のペインで選んでいたタブになる（docs/parity-random.md）', '選んでいるタブが変わった', () =>
      withApp({ files: { 'a.md': '# a\n', 'b.md': '# b\n', 'c.md': '# c\n', 'd.md': '# d\n' }, prefs: { previewTabs: false } }, async (app) => {
        await app.quickOpen('a', 'vault/a.md');
        await app.quickOpen('b', 'vault/b.md');
        await app.key('Ctrl+\\');
        await app.quickOpen('c', 'vault/c.md');
        await app.quickOpen('d', 'vault/d.md');
        await app.waitFor((s) => s.active_left === false && s.other_tabs?.length, { message: '前提: 右のペインを操作中' });
        await app.command('分割を閉じる');
        const before = await app.waitFor((s) => s.quick === null && !s.other_tabs, { message: '分割が閉じない' });
        const active = before.tabs.find((t) => t.active)?.file;
        await app.restart();
        await app.waitFor((s) => s.ready && s.tabs.length === before.tabs.length, { timeout: 8000, message: 'タブが戻らない' });
        const after = (await app.state()).tabs.find((t) => t.active)?.file;
        assert.equal(after, active, '選んでいるタブが変わった');
      }),
    ),
  );

  // 無作為の操作が見つけた不具合（種 2 の 379 回目・種 3 の 6091 回目。2026-11-30）を、縮めて例のテストに写したもの（R107）。
  //   この起動で作ったメモを、作ってすぐ（控えに書く前に）再起動すると、そのタブが戻らなかった（右のペインなら分割ごと消えた）。
  //   起動の 1 段目（前の控えだけの一覧）に無いメモのタブは、2 段目まで待って開き直すように直したので、ふつうのケースにした
  //   （直す前は known の印で、保存から閉じ終わるまでの時間で揺れを避けていた。直した後は時間に関わらず戻る）
  async function newMemoThenRestart({ split }) {
    await withApp({ files: { 'a.md': '# a\n' }, prefs: { previewTabs: false } }, async (app) => {
      await app.quickOpen('a', 'vault/a.md');
      if (split) await app.key('Ctrl+\\');
      await app.key('Ctrl+N');
      await app.waitFor((s) => s.doc && s.focus === 'editor', { message: '新しいメモの本文にフォーカスが来ない' });
      await app.type('新');
      await app.key('Enter');
      await app.type('本文');
      await app.key('Ctrl+S');
      // 保存は裏で書くので、遅いディスク（JADE_E2E_SLOW_DISK_MS 3000 で、書く・版を残すで約 6 秒）でも待てる長さにする
      //   （既定の 5 秒では足りなかった。save-async の 2 人目のレビュー）
      await app.waitFor((s) => s.doc?.file === 'vault/新.md' && !s.doc.dirty, { timeout: 20000, message: '保存して「新.md」にならない' });
      if (split) await app.key('Ctrl+Alt+ArrowLeft');
      await app.restart();
      const back = split ? (s) => JSON.stringify(s.other_tabs) === '["vault/新.md"]' : (s) => s.tabs.some((x) => x.file === 'vault/新.md');
      const restored = await app.waitFor(back, { timeout: 8000 }).then(() => true, () => false);
      assert.equal(restored, X(true, false), split ? '右のペインと作ったメモのタブが戻らない' : '作ったメモのタブが戻らない');
    });
  }
  it('（jade-rs）この起動で作ったメモを、作ってすぐ再起動しても、タブが戻る', { timeout: RESTART_CASE_TIMEOUT_MS }, () => newMemoThenRestart({ split: false }));
  it('（jade-rs）分割した右のペインに、この起動で作ったメモを開いて再起動しても、右のペインとタブが戻る', { timeout: RESTART_CASE_TIMEOUT_MS }, () => newMemoThenRestart({ split: true }));

  // 種 1 の 101 回目で見つけた「サイドバーを隠して再起動すると Ctrl+P が効かない」（R99）は直り、
  // 同じ名前の例のテストが focus.test.mjs にある
});
