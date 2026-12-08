// （jade-rs）入力補完の候補を入れたら、候補の窓を閉じる。次の Enter はふつうの改行になる。
//   CodeMirror 6 は、候補を入れる書き換えに input.complete を付け、その書き換えで補完を閉じる（@codemirror/autocomplete
//   dist/index.js 950〜960 行の getUpdateType。activateOnCompletion は既定で false なので Reset だけ）。次に字を打つ（input.type）と、
//   また候補を探す。
//   前は、# のタグの候補を Enter・Tab・クリックで入れると、入れた「#タグ」がまた「#検索語」の形に当たり、同じ候補で窓が出直した。
//   Enter を何度押しても同じ置き換えを繰り返し、窓が消えず、改行にもならなかった（2026-12-07 のユーザーの報告）
import assert from 'node:assert/strict';
import { describe, it, before, after, App, X } from '../lib.mjs';

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

describe('（jade-rs）入力補完: 候補を入れたら窓を閉じ、次の Enter は改行', () => {
  let app;
  before(async () => {
    app = await App.launch({
      files: {
        'メモ.md': '',
        // タグはメモの多い順に並ぶ（プロジェクトが先）
        'タグ1.md': '本文 #プロジェクト\n',
        'タグ2.md': '本文 #プロジェクト\n',
        'タグ3.md': '本文 #プロジェクト管理\n',
        'リンク先.md': '# 見出し\n\n本文\n\n## 準備\n',
      },
    });
    await app.openMemo('メモ');
  });
  after(() => app?.close());

  const ed = async () => (await app.state()).editing;

  // 空の本文で text を打ち、候補に want が出るまで待つ
  async function openWith(text, want) {
    await app.setDoc('');
    await app.type(text);
    await app.waitFor((s) => s.editing?.completion?.items.includes(want), { message: `「${text}」で候補に ${want} が出ません` });
    await sleep(100);
  }

  // 候補を入れた後: 本文が want で、窓が閉じていて、次の Enter がふつうの改行になる
  async function assertAccepted(want) {
    assert.equal(await app.doc(), want, '候補が入っていない');
    assert.equal((await ed()).completion, X(null, '（外した値）'), '候補を入れた後も、候補の窓が出たまま');
    await app.key('Enter');
    assert.equal(await app.doc(), `${want}\n`, '候補を入れた後の Enter が、改行にならない');
  }

  it('（jade-rs）# のタグ: Enter で入れると窓が閉じ、次の Enter は改行', async () => {
    await openWith('#プロ', '#プロジェクト');
    await app.key('Enter');
    await assertAccepted('#プロジェクト');
  });

  it('（jade-rs）# のタグ: Tab で入れると窓が閉じ、次の Enter は改行', async () => {
    await openWith('#プロ', '#プロジェクト');
    await app.key('Tab');
    await assertAccepted('#プロジェクト');
  });

  it('（jade-rs）# のタグ: 候補をクリックして入れると窓が閉じ、次の Enter は改行', async () => {
    await openWith('#プロ', '#プロジェクト管理');
    const items = (await ed()).completion.items;
    await app.click(`#complete-${items.indexOf('#プロジェクト管理')}`);
    await assertAccepted('#プロジェクト管理');
  });

  it('（jade-rs）# のタグ: 名前を打ち終えて候補が 1 件だけでも、Enter で窓が閉じ、次の Enter は改行', async () => {
    await openWith('#プロジェクト管理', '#プロジェクト管理');
    assert.deepEqual((await ed()).completion.items, ['#プロジェクト管理']);
    await app.key('Enter');
    await assertAccepted('#プロジェクト管理');
  });

  it('（jade-rs）# のタグ: 入れた後に字を打つと、また候補を出す（CodeMirror の activateOnTyping）', async () => {
    await openWith('#プロ', '#プロジェクト');
    await app.key('Enter');
    assert.equal((await ed()).completion, X(null, '（外した値）'), '候補を入れた後も、候補の窓が出たまま');
    await app.type('管');
    await app.waitFor((s) => s.editing?.completion?.items.includes('#プロジェクト管理'), { message: '入れた後に字を打っても、候補が出ません' });
  });

  it('（jade-rs）[[ のリンク: Enter で入れると窓が閉じ、次の Enter は改行', async () => {
    await openWith('[[リンク', 'リンク先');
    await app.key('Enter');
    await assertAccepted('[[リンク先]]');
  });

  it('（jade-rs）[[メモ# の見出し: Enter で入れると窓が閉じ、次の Enter は改行', async () => {
    await openWith('[[リンク先#準', '準備');
    await app.key('Enter');
    await assertAccepted('[[リンク先#準備]]');
  });

  it('（jade-rs）/ の書式: Enter で入れると窓が閉じ、次の Enter は改行', async () => {
    await openWith('/h2', '見出し2');
    await app.key('Enter');
    assert.equal(await app.doc(), '## ');
    assert.equal((await ed()).completion, X(null, '（外した値）'), '書式を入れた後も、候補の窓が出たまま');
  });

  it('（jade-rs）/ の「メモへのリンク」は、入れた「[[」でメモの候補を出す（format.js 191 行の startCompletion）', async () => {
    await openWith('/wiki', 'メモへのリンク [[ ]]');
    await app.key('Enter');
    assert.equal(await app.doc(), '[[');
    await app.waitFor((s) => X(s.editing?.completion?.items.includes('リンク先'), false), { message: '/ で [[ を入れても、メモの候補が出ません' });
  });
});
