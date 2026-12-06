// 編集欄の無作為の操作（Electron 版の test/renderer/randomops.js の書き起こし。docs/parity-random.md）。
//   並びの作り方と約束は tools/e2e/random/editor.mjs。ここでは短く回す（関門 ②）。
//   種は決まった値（GATE_SEED）。長く回すとき（時刻の種）は tools/e2e/random/run.mjs。
//   失敗したら、出た種を JADE_RANDOM_SEED に、JADE_RANDOM_RUNS=1 にして回すと、同じ並びをやり直し、縮める
import assert from 'node:assert/strict';
import { describe, it, before, after, withApp, known, App, X } from '../lib.mjs';
import { explore, report } from '../random/editor.mjs';
import { seedFrom } from '../random/rng.mjs';

const memo = { files: { '乱.md': '' } };

describe('無作為な操作の並び（編集欄・キー）', () => {
  // 起動は before で済ませ、ケースの時間に起動の待ちを入れない
  let app;
  before(async () => {
    app = await App.launch(memo);
    await app.openMemo('乱');
  });
  after(() => app?.kill());

  it('（jade-rs）無作為な操作の並び: キー（Enter・Ctrl+B・Ctrl+Z）が、本物の編集欄の割り当てで動く', async () => {
      // 無作為のテストが、何も起きない操作を並べているだけにならないよう、キーの送り方が本物の割り当てで動くことを確かめる
      await app.loadDoc('- 項目');
      await app.select(4);
      await app.key('Enter');
      assert.equal(await app.doc(), X('- 項目\n- ', '- 項目\n'), 'Enter で箇条書きが続かない');
      await app.type('太字');
      await app.select(7, 9);
      await app.key('Ctrl+B');
      assert.match(await app.doc(), /\*\*太字\*\*$/, 'Ctrl+B で太字にならない');
      for (let i = 0; i < 10; i++) await app.key('Ctrl+Z');
      assert.equal(await app.doc(), '- 項目', 'Ctrl+Z で最初に戻らない');
  });
});

describe('無作為な操作の並び（編集欄・見つけた不具合）', () => {
  // 無作為の操作が見つけた不具合（種 91。2026-11-30）を、縮めて例のテストに写したもの。
  // R109 で直したので、「既知の不具合」の印を外した（前は、ここで panic して落ちていた）
  it('（jade-rs）後ろ向きに複数行を選んで箇条書きにしても、落ちない', () =>
    withApp(memo, async (app) => {
      await app.openMemo('乱');
      const doc = '>|[|見出し\n---\n\n本文 $x$ と ~~消し~~ と *斜体*\n\n---\n';
      await app.loadDoc(doc);
      // 「本文」の行の中ほどから、2 行目の「---」の前まで、後ろ向きに選ぶ（種 91 の 0.89〜0.29）
      await app.select(Math.round(0.8909364072061116 * doc.length), Math.round(0.2909418880185559 * doc.length));
      await app.key('Ctrl+Shift+8').catch(() => {});
      const s = await app.state();
      assert.ok(s.doc.text.includes('- 本文'), '箇条書きにならない');
    }));

  // 無作為の操作が見つけた不具合（種 5344。2026-11-30）を、縮めて例のテストに写したもの。
  // R105 で直したので、「既知の不具合」の印を外した（前は、ここで panic して落ちていた）
  it('（jade-rs）本文の末尾から前の行まで後ろ向きに選んで Alt+↓ を押しても、落ちない', () =>
    withApp(memo, async (app) => {
      await app.openMemo('乱');
      const doc = '# 見出し\n\n本文 **太字** と `code` と [[メモ]] と #タグ\n';
      await app.loadDoc(doc);
      // 末尾（最後の改行の後）から「 と #タグ」の前まで、後ろ向きに選ぶ（種 5344 の 1.00〜0.81）
      await app.select(doc.length, Math.round(0.812709942692225 * doc.length));
      await app.key('Alt+ArrowDown');
      const s = await app.state();
      assert.ok(s.doc.selection.every((p) => p <= s.doc.text.length), '選択が本文の外');
    }));

});

// 関門 ② の種。決まった値にする（コミットが同じなら、何回回しても同じ並び。この枝と関わらない変更の関門が、
// 回すたびに別の並びに当たって落ちないように）。時刻の種で探すのは、長く回す道具（tools/e2e/random/run.mjs・soak.ps1）だけ
const GATE_SEED = 20261130;

describe('無作為な操作の並び（編集欄・性質）', () => {
  // メモを開いたアプリ。起動は before で済ませ、ケースの時間（120 秒）に起動の待ちを入れない（混んでいるときに、起動だけで落ちないように）
  const fresh = async () => {
    const a = await App.launch(memo);
    await a.openMemo('乱');
    return a;
  };
  let first = null;
  before(async () => {
    first = await fresh();
  });
  // 性質のケースを飛ばした（-Case で前に落ちた種だけを選んだ）ときも、起動したアプリを閉じる（閉じないと、回しが終わらない）。
  //   性質のケースが閉じた後なら、もう一度閉じても何も起きない
  after(() => first?.kill().catch(() => {}));

  // 12 通りで、空いた PC で 5 秒ほど。混んだ回の分も見込み、ケースの時間切れは 300 秒にする（random-app と同じ）。
  //   時間切れの 30 秒前で止め、種と何通り目まで進んだかを NG の文に入れる（時間切れの NG には出ないため。console.log は
  //   run.mjs が出さないので、種は NG の文に入れる）
  const CASE_TIMEOUT_MS = 300_000;
  it('（jade-rs）無作為な操作の並び（性質）: どの操作でも落ちず、選択は本文の中にあり、最後まで元に戻すと最初の本文に戻る', { timeout: CASE_TIMEOUT_MS }, async () => {
    // 12 通り。種と回数は JADE_RANDOM_SEED・JADE_RANDOM_RUNS で変えられ、種を渡したときだけ、破れた並びを縮める
    // （関門 ② では縮めない。縮めるのは、起動し直しを繰り返して時間がかかるため）
    const given = process.env.JADE_RANDOM_SEED;
    const seed = given ? seedFrom('JADE_RANDOM_SEED') : GATE_SEED;
    const runs = Number(process.env.JADE_RANDOM_RUNS) || 12;
    const deadline = Date.now() + CASE_TIMEOUT_MS - 30_000;
    const known = [];
    // fresh は、既知の落ち方の後に起動し直して続けるためと、種を渡したときに縮めるため
    const { failure, app, stopped } = await explore(first, { seed, runs, fresh, shrinkTries: given ? 60 : 0, until: () => Date.now() < deadline, onKnown: (id, s) => known.push(`${id}（種 ${s}）`) });
    // 破れた・既知の落ち方をしたアプリは、片付けるときに落ちたことを投げるので、ここでは投げずに止める
    //   （破れの中身は failure に入っている）。何も無ければ、最後の確かめの後に落ちていないかも片付けで見る
    if (failure || known.length) await app.kill().catch(() => {});
    else await app.kill();
    if (known.length) console.log(`当たった既知の不具合: ${known.join('・')}`);
    assert.equal(failure && report(failure), X(null, 'わざと外した期待'), `種 ${seed} から ${runs} 通り`);
    assert.equal(stopped, undefined, `時間内に ${runs} 通りを終えられなかった（種 ${seed}、${stopped} 通りまで。JADE_RANDOM_SEED=${seed} でやり直せる）`);
  });

  // 前に落ちた種。長く回す道具（run.mjs・soak.ps1）が見つけ、直した不具合の並びを、関門で毎回 1 通りずつ回す。
  //   関門の 12 通り（GATE_SEED から）は決まった並びなので、ほかの種で見つけた並びには届かない（20261330 は GATE_SEED の
  //   201 通り目）。見つけて直したら、ここに種を足す
  const FAILED_SEEDS = [
    // ホイールで流して PageDown の直後に打った字が、動く前の位置に入った（PageDown が後のコマでカーソルを動かしていた。
    //   2026-12-03。種 20261203 の 128 通り目。editing.test.mjs の「カーソルが画面の外でも」）
    20261330,
  ];
  it('（jade-rs）無作為な操作の並び（前に落ちた種）: 前に約束が破れた並びが、もう破れない', { timeout: CASE_TIMEOUT_MS }, async () => {
    let app = await fresh();
    const broken = [];
    for (const seed of FAILED_SEEDS) {
      const r = await explore(app, { seed, runs: 1, fresh, shrinkTries: 0 });
      app = r.app;
      if (r.failure) {
        broken.push(report(r.failure));
        await app.kill().catch(() => {});
        app = await fresh();
      }
    }
    await app.kill();
    assert.deepEqual(broken, X([], ['（外した値）']), `前に落ちた種（${FAILED_SEEDS.join('・')}）`);
  });
});
