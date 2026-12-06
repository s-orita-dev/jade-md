// Electron 版の test/e2e/search.test.js を書き起こしたもの。検索欄（正規表現の検索と、誤った正規表現の案内）
import assert from 'node:assert/strict';
import { describe, it, before, after, App, X } from '../lib.mjs';

describe('検索の正規表現', () => {
  let app;
  before(async () => {
    app = await App.launch({ files: { 'abc.md': 'abc123\n', 'xyz.md': 'xyz\n' } });
  });
  after(() => app?.kill());

  // 検索欄の文字を入れる（Electron 版の #search の value と input）
  const search = (q) => app.area('search', 'set', { q });
  // 検索欄の下の案内（出ていなければ null）。条件にできなかった語の文を「 / 」でつないだ 1 行（list.js の renderSearchError）
  const errorText = async () => (await app.state()).sidebar.search_errors.join(' / ') || null;
  const invalid = async () => (await app.state()).sidebar.search_invalid;
  // 一覧に出ているメモの題
  const memoTitles = async () => {
    const s = await app.state();
    return s.rows.filter((r) => r.startsWith('memo:')).map((r) => s.memos.find((m) => `memo:${m.file}` === r)?.title);
  };

  it('正しい正規表現では絞り込み、案内は出さない', async () => {
    await search('/\\d+/');
    await app.waitFor((s) => s.rows.filter((r) => r.startsWith('memo:')).length === 1, { message: '正規表現で絞り込めません' });
    assert.deepEqual(await memoTitles(), [X('abc', 'xyz')]);
    assert.equal(await errorText(), null);
    assert.equal(await invalid(), false);
  });

  it(
    '誤った正規表現は、検索欄の下に理由を出し、入力欄を赤くする',
    async () => {
      await search('/[/');
      await app.waitFor((s) => s.sidebar.search_errors.length > 0, { message: '誤った正規表現の案内が出ません' });
      assert.equal(await invalid(), true, '入力欄が赤くなりません');
      assert.equal(await errorText(), X('正規表現が正しくありません: /[/', '違う'), '案内の文が違います');
      // 詳しい理由はマウスを乗せたときだけ出す
      assert.match(await app.tooltip('#search-error'), /^正規表現が正しくありません: \/\[\/（.+）$/);
    },
  );

  it('入力の文字が HTML として解釈されない', async () => {
    await search('/<b>[/');
    await app.waitFor((s) => s.sidebar.search_errors.join('').includes('<b>'), { message: '案内が変わりません' });
    // GPUI の文字として出すので、<b> は HTML の要素にならず、そのままの字で出る
    assert.match(await errorText(), X(/<b>\[/, /^<b>$/));
  });

  it('正しく直すと、案内が消える', async () => {
    await search('/[a-c]+/');
    await app.waitFor((s) => s.sidebar.search_errors.length === 0, { message: '案内が消えません' });
    assert.deepEqual(await memoTitles(), ['abc']);
    assert.equal(await invalid(), X(false, true));
  });

  it('検索欄を空にすると、案内は出ない', async () => {
    await search('/[/');
    await app.waitFor((s) => s.sidebar.search_errors.length > 0, { message: '案内が出ません' });
    await search('');
    await app.waitFor((s) => s.sidebar.search_errors.length === X(0, 1), { message: '空にしても案内が残っています' });
  });
});

// （jade-rs）Electron 版は、検索の結果も階層のツリーで出す（list.js 462〜486 行の buildRows。一致したメモのあるフォルダだけを開いて出す）。
//   jade-rs は前は、メモを平らに並べ、どのフォルダのメモか分からなかった（同じ名前のメモが別のフォルダにあると見分けられない）
describe('検索の結果のツリー', () => {
  let app;
  before(async () => {
    app = await App.launch({
      files: {
        '案件A/議事録.md': '予算を決めた\n',
        '案件B/議事録.md': '予算は来週\n',
        '案件B/下書き/メモ.md': '予算の案\n',
        '案件C/議事録.md': '関係ない\n',
      },
    });
  });
  after(() => app?.kill());

  it('（jade-rs）一致したメモを、そのフォルダの下に出す。一致の無いフォルダは出さない', async () => {
    await app.area('search', 'set', { q: '予算' });
    const s = await app.waitFor((s) => s.sidebar.search_rows.length > 0, { message: '検索の結果が出ません' });
    assert.deepEqual(s.sidebar.search_rows, [
      'dir:vault',
      'dir:vault/案件A',
      'memo:vault/案件A/議事録.md',
      'dir:vault/案件B',
      X('dir:vault/案件B/下書き', 'dir:vault/案件C'),
      'memo:vault/案件B/下書き/メモ.md',
      'memo:vault/案件B/議事録.md',
    ]);
    // 上下キーでたどる順も、一覧の上からの順（フォルダの行は飛ばす）
    assert.deepEqual(s.rows, ['memo:vault/案件A/議事録.md', 'memo:vault/案件B/下書き/メモ.md', 'memo:vault/案件B/議事録.md']);
  });

  it('（jade-rs）フォルダの行は描いた一覧に出て、字下げで階層が分かる', async () => {
    await app.area('search', 'set', { q: '予算' });
    // 行の名前の 1 文字目の左端（行の枠は左右いっぱいなので、字の位置で比べる）。1 段の字下げは 16px（style.css の --d × 16px）
    const left = async (name) => {
      await app.target(name);
      return Math.min(...(await app.painted(name)).glyphs.map((g) => g.visible[0]));
    };
    const parent = await left('row:dir:vault/案件B');
    const child = await left('row:dir:vault/案件B/下書き');
    assert.ok(Math.abs(child - parent - X(16, 0)) <= 1, `字下げが 1 段（16px）ではありません: ${parent} → ${child}`);
  });
});
