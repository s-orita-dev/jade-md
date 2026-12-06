// 配った版（E2E の口が閉じた release 版）で、成り立たない範囲の置き換え（逆・本文の外・字の途中）が来ても、落ちず、本文を変えず、
//   エラーの記録に 1 行書き、その後に打った字がふつうに入り、保存できる（Buffer::replace の守り。editor/input.rs の reject_edit）。
//   E2E の版ではふだん panic にしている（関門と無作為の操作で拾うため）ので、JADE_E2E_SOFT_GUARD=1 で、配った版と同じ道にして確かめる。
//   成り立たない範囲は、E2E の命令 editing.bad_edit（本文のバイトの位置）で、編集欄の置き換えの口（edit_with）へ直に流す。
//   ケースごとにアプリを分ける（前のケースの保存の読み直しが、次のケースの本文の入れ替えの後に届いて、本文が変わることがあった）
import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { describe, it, withApp, X } from '../lib.mjs';

const DOC = '日本語😀éx\n';
const OPTS = { files: { 'メモ.md': DOC }, env: { JADE_E2E_SOFT_GUARD: '1' } };

describe('（jade-rs）成り立たない範囲の置き換えが来ても、配った版は落ちない', () => {
  const entries = (app) => {
    const file = join(app.appData, 'jade-gpui', 'logs', 'errors.log');
    return (existsSync(file) ? readFileSync(file, 'utf8').split('\n').filter(Boolean) : []).map((l) => JSON.parse(l));
  };

  // [名前, 始め, 終わり]（本文のバイトの位置。日本語 0..9・絵文字 9..13・e 13・結合文字 14..16・x 16・改行 17）
  for (const [name, from, to] of [
    ['逆の範囲', 5, 2],
    ['本文の外', 0, 100],
    ['日本語の字の途中', 1, 3],
    ['絵文字の途中', 10, 13],
    ['結合文字の途中', 15, 16],
  ]) {
    it(`（jade-rs）${name}（${from}..${to}）の置き換えで落ちず、本文を変えず、記録に 1 行書き、続けて打てて保存できる`, () =>
      withApp(OPTS, async (app) => {
        await app.openMemo('メモ');
        await app.select(DOC.length - 1);
        await app.send('frame');
        const before = entries(app).length;
        await app.area('editing', 'bad_edit', { from, to, text: 'X' });
        await app.send('frame');
        assert.equal(app.crashed(), null, '落ちた');
        const s = await app.state();
        assert.equal(s.doc.text, X(DOC, `${DOC}?`), '本文が変わった');
        const added = entries(app).slice(before);
        assert.equal(added.length, 1, `記録が 1 行でない: ${JSON.stringify(added)}`);
        assert.match(added[0].message, new RegExp(`${from}\\.\\.${to}`), '記録に範囲が無い');
        assert.ok(!added[0].message.includes('日本語'), '記録に本文が出た');
        // 続けて打った字が、ふつうに入る（カーソルは本文の中・字の境目にある）
        await app.type('続');
        const t = (await app.state()).doc.text;
        assert.ok(t.includes('続'), `打った字が入らない: ${JSON.stringify(t)}`);
        await app.key('Ctrl+S');
        await app.waitFile('メモ.md', (f) => f === t, { timeout: 5000 });
      }));
  }
});

// 守りが断ったら、打った字・置換・補完の確定が黙って消えないよう、ユーザーに知らせる（同じ起動で 1 回だけ。記録には毎回残す）。
//   断られた操作の続き（置換の数の知らせ・次の一致への移り・/ の書式）は進めない。
//   ふつうの操作の道で断らせるのに、E2E の命令 editing.spoil_next_edit（次の置き換えの範囲を本文の外に向ける）を使う
const NOTICE = '入力を反映できませんでした（記録に残しました）';
const guardNotices = (s) => s.notices.filter((t) => t.includes(NOTICE)).length;

describe('（jade-rs）守りが断ったら知らせ、断られた操作の続きを進めない', () => {
  it('（jade-rs）断られたら「入力を反映できませんでした」と知らせる。同じ起動で 2 回断られても、知らせは 1 回', () =>
    withApp(OPTS, async (app) => {
      await app.openMemo('メモ');
      await app.area('editing', 'bad_edit', { from: 5, to: 2, text: 'X' });
      await app.send('frame');
      await app.area('editing', 'bad_edit', { from: 0, to: 100, text: 'X' });
      await app.send('frame');
      assert.equal(guardNotices(await app.state()), X(1, 0), '知らせが 1 回でない');
    }));

  it('（jade-rs）すべて置換が断られたら、「n か所を置換しました」と知らせない', () =>
    withApp({ files: { 'メモ.md': 'apple apple\n' }, env: OPTS.env }, async (app) => {
      await app.openMemo('メモ');
      await app.key('Ctrl+F');
      await app.waitFor((s) => s.editing?.find?.focused, { message: '検索欄が開きません' });
      await app.type('apple');
      await app.waitFor((s) => s.editing?.find?.count === 2, { message: '一致の数が 2 になりません' });
      await app.key('Ctrl+H');
      await app.waitFor((s) => s.editing?.find?.replace, { message: '置換の欄が開きません' });
      await app.click('#replace-input');
      await app.type('pear');
      await app.area('editing', 'spoil_next_edit');
      await app.click('#replace-all');
      await app.send('frame');
      const s = await app.state();
      assert.equal(s.doc.text, 'apple apple\n', '本文が変わった');
      const said = s.notices.filter((t) => t.includes('か所を置換しました'));
      assert.deepEqual(said, X([], ['2 か所を置換しました']), '置き換えていないのに、置換した数を知らせた');
      assert.equal(guardNotices(s), 1, '断られたことを知らせない');
    }));

  it('（jade-rs）1 件の置換が断られたら、次の一致へ移らない（置き換えていない一致を選んだまま）', () =>
    withApp({ files: { 'メモ.md': 'ab ab ab\n' }, env: OPTS.env }, async (app) => {
      await app.openMemo('メモ');
      await app.key('Ctrl+F');
      await app.waitFor((s) => s.editing?.find?.focused, { message: '検索欄が開きません' });
      await app.type('ab');
      await app.waitFor((s) => s.editing?.find?.count === 3, { message: '一致の数が 3 になりません' });
      await app.key('Ctrl+H');
      await app.waitFor((s) => s.editing?.find?.replace, { message: '置換の欄が開きません' });
      await app.click('#replace-input');
      await app.type('X');
      await app.select(0, 2);
      await app.area('editing', 'spoil_next_edit');
      await app.click('#replace-one');
      await app.send('frame');
      const s = await app.state();
      assert.equal(s.doc.text, 'ab ab ab\n', '本文が変わった');
      assert.deepEqual(s.doc.selection, X([0, 2], [3, 5]), '置き換えていないのに、次の一致へ移った');
    }));

  it('（jade-rs）/ の候補の確定で「/」を消すのが断られたら、書式を入れない', () =>
    withApp({ files: { 'メモ.md': '本文\n\n' }, env: OPTS.env }, async (app) => {
      await app.openMemo('メモ');
      // / の候補は行の頭で出る（空の行に置く）
      await app.select(3);
      await app.type('/');
      await app.waitFor((s) => (s.editing?.completion?.items?.length ?? 0) > 0, { message: '/ の候補が出ません' });
      await app.area('editing', 'spoil_next_edit');
      await app.key('Enter');
      await app.send('frame');
      const t = (await app.state()).doc.text;
      assert.equal(t, X('本文\n/\n', '本文\n/****\n'), `「/」を消せなかったのに、書式を入れた: ${JSON.stringify(t)}`);
    }));
});

// まとめての置き換え（try_replace_many）が断られた後も、選択と足したカーソル・未保存の印・元に戻すの束は変わらない
//   （断られた操作が、空の束を積んだり、前の束を壊したりしない）
describe('（jade-rs）まとめての置き換えが断られても、選択・未保存の印・元に戻すの束は変わらない', () => {
  const LINES = '一\n二\n三\n';
  const RANGES = [[1, 1], [3, 3]];
  const look = async (app) => {
    const s = await app.state();
    return { text: s.doc.text, dirty: s.doc.dirty, sel: s.editing.selections };
  };

  // [名前, 断らせる操作, 断られない同じ操作の後の本文]
  for (const [name, act, done] of [
    ['足したカーソルで打つ', (app) => app.type('X'), '一X\n二X\n三\n'],
    ['足したカーソルで行を下へ動かす（Alt+↓）', (app) => app.key('Alt+Down'), '三\n一\n二\n'],
  ]) {
    it(`（jade-rs）${name}が断られても、選択と足したカーソル・未保存の印・Ctrl+Z の束が変わらない`, () =>
      withApp({ files: { 'メモ.md': LINES }, env: OPTS.env }, async (app) => {
        await app.openMemo('メモ');
        await app.area('editing', 'select_ranges', { ranges: RANGES });
        const clean = await look(app);
        assert.deepEqual(clean.sel, RANGES, '足したカーソルが置けない');
        assert.equal(clean.dirty, false, '開いただけで未保存になった');
        // 保存済みの本文で断られる: 本文・選択・未保存の印は、そのまま
        await app.area('editing', 'spoil_next_edit');
        await act(app);
        await app.send('frame');
        assert.deepEqual(await look(app), clean, '断られた後に、本文・選択・未保存の印が変わった');
        // ふつうに 1 回効かせてから、もう一度断られる。Ctrl+Z 1 回で、効かせた 1 回だけが戻る
        await act(app);
        await app.send('frame');
        const after = await look(app);
        assert.equal(after.text, done, '断られない同じ操作が効かない');
        await app.area('editing', 'spoil_next_edit');
        await act(app);
        await app.send('frame');
        assert.deepEqual(await look(app), after, '2 回目に断られた後に、本文・選択・未保存の印が変わった');
        await app.key('Ctrl+Z');
        await app.send('frame');
        assert.equal((await app.state()).doc.text, LINES, 'Ctrl+Z 1 回で、効かせた操作が戻らない（断られた操作が束を積んだ・壊した）');
      }));
  }
});
