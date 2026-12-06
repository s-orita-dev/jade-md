// Electron 版の test/e2e/foreign.test.js を書き起こしたもの。よそのツール（Obsidian・GitHub・VS Code）で書いた
// Markdown の画像とメモ間のリンクを、表示・移動できるか。
//   画像: メモのフォルダからの相対パス・%20 で符号化した名前・<> で囲んだ空白入りの名前・Obsidian の ![[名前]]。
//   リンク: [文字](別のメモ.md)・(../フォルダ/メモ.md#見出し)・%20。ルートの外のファイルは読ませない
import assert from 'node:assert/strict';
import { writeFileSync, unlinkSync } from 'node:fs';
import { join } from 'node:path';
import { describe, it, before, after, App, X, waitUntil, EXTERNAL_TIMEOUT } from '../lib.mjs';

const svg = (w, h, color = 'red') => `<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${h}"><rect width="${w}" height="${h}" fill="${color}"/></svg>`;

const BODY = [
  '# よその書き方',
  '',
  '![a](./images/a.svg)',
  '',
  '![b](assets/b.svg)',
  '',
  '![c](../img/c.svg)',
  '',
  '![d](images/Pasted%20image%2020261123.svg)',
  '',
  '![e](<assets/e f.svg>)',
  '',
  '![[w.svg]]',
  '',
  '![[r.svg|120]]',
  '',
  '![外](../../outside.svg)',
  '',
  '[同じフォルダ](別のメモ.md)',
  '',
  '[上のフォルダ](../上のメモ.md#手順)',
  '',
  '[空白の名前](space%20name.md)',
  '',
  '[無いメモ](nothing.md)',
  '',
  '末尾',
].join('\n');

// 画像の行（説明の名前 → 行の書き方。Electron 版の結果の名前と同じ）
const IMAGES = {
  a: '![a](./images/a.svg)',
  b: '![b](assets/b.svg)',
  c: '![c](../img/c.svg)',
  d: '![d](images/Pasted%20image%2020261123.svg)',
  e: '![e](<assets/e f.svg>)',
  '[[w.svg]]': '![[w.svg]]',
  '[[r.svg]]': '![[r.svg|120]]',
  外: '![外](../../outside.svg)',
};

describe('よそのツールで書いた Markdown の画像とリンク', () => {
  let app;
  before(async () => {
    app = await App.launch({
      files: {
        'notes/外の書き方.md': BODY + '\n',
        'notes/images/a.svg': svg(40, 20),
        'notes/assets/b.svg': svg(41, 20),
        'img/c.svg': svg(42, 20),
        'notes/images/Pasted image 20261123.svg': svg(43, 20),
        'notes/assets/e f.svg': svg(44, 20),
        'notes/w.svg': svg(45, 20),
        'attachments/r.svg': svg(46, 20),
        'notes/別のメモ.md': '同じフォルダのメモ\n',
        '上のメモ.md': '1行目\n2行目\n\n## 手順\n\n手順の本文\n',
        'notes/space name.md': '空白入りの名前のメモ\n',
      },
      // ルート（vault）の外に置いた画像。notes/ から ../../outside.svg で指しても読ませない
      beforeStart: (a) => writeFileSync(join(a.vault, '..', 'outside.svg'), svg(47, 20)),
    });
  });
  after(() => app?.kill());

  // 本文の画像の出方（説明の名前 → 描いた幅。描いていなければ 0）。Electron 版は読み込んだ画像の naturalWidth を見る。
  // jade-rs は画像の要素（#image-<行の本文の位置（バイト）>。1px の枠を含む）の幅から枠を除いた幅で見る（画面の px に丸めた分の 1px 未満は許す）
  const loaded = async () => {
    const doc = await app.doc();
    return waitUntil(
      async () => {
        const els = await app.elements('image-');
        const out = {};
        for (const [name, line] of Object.entries(IMAGES)) {
          const at = Buffer.byteLength(doc.slice(0, doc.indexOf(line)));
          const el = els.find((e) => e.id === `image-${at}`);
          out[name] = el ? el.bounds[2] - 2 : 0;
        }
        // 読み込みが終わるまで、幅が決まらない（ルートの外の 1 つを除いて、出そろうのを待つ）
        return Object.values(out).filter((w) => w > 0).length >= 7 ? out : null;
      },
      { message: '本文の画像が出そろいません' },
    );
  };
  const near = (got, want, what) => assert.ok(Math.abs(got - want) < 1, `${what}（幅 ${got}、見込み ${want}）`);

  it('相対パス・符号化した名前・空白入りの名前・![[名前]] の画像を表示する。ルートの外は読まない', async () => {
    await app.openMemo('外の書き方');
    const got = await loaded();
    near(got.a, X(40, 0), './images/ の画像');
    near(got.b, 41, 'assets/ の画像');
    near(got.c, 42, '../img/ の画像');
    near(got.d, 43, '%20 で符号化した名前の画像');
    near(got.e, 44, '<> で囲んだ空白入りの名前の画像');
    near(got['[[w.svg]]'], 45, '![[名前]]（メモのフォルダ）の画像');
    // ![[r.svg|120]] は幅の指定があるので、幅は 120（Electron 版は naturalWidth 46 と style.width 120px を別に見る）
    near(got['[[r.svg]]'], 120, '![[名前]]（ルートの中を名前で探す）の画像・![[名前|幅]] の幅');
    assert.equal(got['外'], 0, 'ルートの外の画像が読めてしまった');
    // ![[ ]] の画像は、まだ無いメモへのリンク（クリックでメモを作る）として出さない
    assert.equal((await app.state()).foreign.editor.wiki_links, 0, '![[画像]] がメモへのリンクになっている');
  });

  const clickLink = async (text) => {
    // 画像が読み込まれると行の位置が動くので、出そろってから位置を測る（画像は本文の上の方にあるので、末尾へ移る前に見る）
    // 開き直したメモは前のカーソルの位置のまま（前のケースで末尾に置いた）なので、先頭へ置いて画像の所を見せる
    await app.select(0);
    await loaded();
    // クリックする行にカーソルがかからないよう、先に末尾へ置く
    const doc = await app.doc();
    await app.select(doc.length);
    // 前の描画での、リンクの文字（[ ] の中）の枠の真ん中を押す。スクロールの後は位置が動くので、
    // 2 回続けて同じ位置のときだけ使う（Electron 版も、2 回の描画のあとも同じ位置のときだけ使う）
    const at = doc.indexOf(`[${text}](`) + 1;
    const range = () => app.area('share', 'range', { from: at, to: at + text.length });
    const b = await waitUntil(
      async () => {
        const r = await range();
        await app.state();
        const again = await range();
        return r && again && r.w > 0 && r.x === again.x && r.y === again.y ? r : null;
      },
      { message: `リンク「${text}」がありません` },
    );
    await app.clickAt(b.x + b.w / 2, b.y + b.h / 2);
  };

  it('[文字](別のメモ.md) のクリックで、同じフォルダのメモを開く', async () => {
    await app.openMemo('外の書き方');
    await clickLink('同じフォルダ');
    await app.waitFor((s) => s.doc?.title === X('別のメモ', '外の書き方'), { message: '別のメモが開きません' });
  });

  it('[文字](../上のメモ.md#手順) のクリックで、上のフォルダのメモを開き、見出しへ移る', async () => {
    await app.openMemo('外の書き方');
    await clickLink('上のフォルダ');
    await app.waitFor((s) => s.doc?.title === '上のメモ', { message: '上のメモが開きません' });
    // カーソルのある行の文字（Electron 版の doc.lineAt(selection.main.head).text）
    const lineAt = (s) => {
      const head = s.doc.selection[1];
      const text = s.doc.text;
      return text.slice(text.lastIndexOf('\n', head - 1) + 1).split('\n')[0];
    };
    const s = await app.waitFor((s) => lineAt(s));
    assert.equal(lineAt(s), X('## 手順', '1行目'), '見出しへ移っていない');
  });

  it('%20 で符号化したメモの名前のリンクも開く。無いメモは、開けないと知らせる', async () => {
    await app.openMemo('外の書き方');
    await clickLink('空白の名前');
    await app.waitFor((s) => s.doc?.title === 'space name', { message: '空白入りの名前のメモが開きません' });
    await app.openMemo('外の書き方');
    const since = (await app.state()).notices.length;
    await clickLink('無いメモ');
    await app.waitFor((s) => s.notices.slice(since).some((t) => t.includes(X('nothing.md', 'something.md'))), { message: '無いメモの知らせが出ません' });
    assert.equal((await app.state()).doc?.title, '外の書き方', '無いメモのリンクで、別のメモに移った');
  });
});

// jade-rs で足したケース（Electron 版の foreign.test.js に無い）。メモの名前を変えたときの [[リンク]] の書き換えは、
// 未保存の変更があるタブのメモにも当てる（Electron 版の wiki.js 104〜128 行: ファイルに書き、開いているタブの本文にも
// 未保存の変更を残したまま当てる）。前は「書き換えられなかったメモ」として知らせるだけだった
describe('（jade-rs）名前を変えたときの [[リンク]] の書き換え', () => {
  let app;
  before(async () => {
    app = await App.launch({
      prefs: { previewTabs: false },
      files: { 'A.md': 'A の本文\n', 'B.md': 'B から [[A]] へ\n' },
    });
  });
  after(() => app?.kill());

  it('（jade-rs）未保存の変更があるタブのメモにも、ファイルと編集中の本文の両方に当てる。Ctrl+Z で編集中の本文だけ戻せる', async () => {
    await app.openMemo('B');
    await app.setDoc('B から [[A]] へ\n追記\n');
    await app.waitFor((s) => s.doc.dirty, { message: 'B が未保存になりません' });
    await app.openMemo('A');
    // 題の欄で A の名前を A2 に変えて保存する
    await app.click('title');
    await app.key('Ctrl+A');
    await app.type('A2');
    await app.key('Ctrl+S');
    await app.answer('リンクを書き換える');
    await app.waitFor((s) => s.notices.some((t) => t.includes('リンクを書き換えました（1件のメモ）')), { message: 'リンクを書き換えた知らせが出ません' });
    // ファイルは、保存してある中身に書き換えを当てたもの（未保存の「追記」は書かない）
    await app.waitFile('B.md', (t) => t === X('B から [[A2]] へ\n', 'B から [[A]] へ\n'), { message: 'B.md のリンクが書き換わりません' });
    const s = await app.state();
    assert.ok(!s.notices.some((t) => t.includes('書き換えられなかった')), `書き換えられなかったと知らせた: ${s.notices.join(' / ')}`);
    // 編集中の本文にも当たり、未保存の変更は残る
    await app.key('Ctrl+1');
    await app.waitFor((s) => s.doc?.title === 'B', { message: 'B のタブに移れません' });
    assert.equal(await app.doc(), 'B から [[A2]] へ\n追記\n', '編集中の本文に当たっていない');
    assert.equal((await app.state()).doc.dirty, true, '未保存の変更が消えた');
    // ほかのアプリでの更新とはみなさない（帯・知らせを出さない）
    assert.ok(!(await app.state()).notices.some((t) => t.includes('他のアプリで更新')), '他のアプリでの更新と知らせた');
    // 保存すると、食い違いとせずに書ける
    await app.key('Ctrl+S');
    await app.waitFile('B.md', (t) => t === 'B から [[A2]] へ\n追記\n', { message: 'B を保存できません' });
    // Ctrl+Z で、書き換えの前に戻せる
    await app.key('Ctrl+Z');
    await app.waitFor((s) => s.doc.text === 'B から [[A]] へ\n追記\n', { message: 'Ctrl+Z で書き換えの前に戻りません' });
  });

  // 前は、書き換えを最初のリンクから最後のリンクまでの 1 つの置き換えとして当てたので、2 つのリンクの間にある
  // カーソル・選択が、最後のリンクの後ろへ飛んだ（Electron 版は変わる所ごとに写すので、同じ字の所に残る。wiki.js 121〜124 行）
  it('（jade-rs）2 つのリンクの間にあるカーソル・選択は、名前を変えた後も同じ字の所に残る', async () => {
    const before = '[[C]] の前 中の字 後 [[C]] と [[C]]\n';
    app.write('C.md', 'C の本文\n');
    app.write('D.md', before);
    await app.waitFor((s) => s.memos.some((m) => m.title === 'C') && s.memos.some((m) => m.title === 'D'), { message: 'C・D が一覧に出ません' });
    await app.openMemo('D');
    await app.setDoc(before + '追記\n');
    // 「中の字」を選ぶ（anchor が前、head が後ろ）
    const at = before.indexOf('中の字');
    await app.select(at, at + '中の字'.length);
    await app.openMemo('C');
    await app.click('title');
    await app.key('Ctrl+A');
    await app.type('新しい C');
    await app.key('Ctrl+S');
    await app.answer('リンクを書き換える');
    await app.waitFile('D.md', (t) => t === '[[新しい C]] の前 中の字 後 [[新しい C]] と [[新しい C]]\n', { message: 'D.md のリンクが書き換わりません' });
    // D のタブへ戻る（一覧の行から開き直すとカーソルが頭へ戻るので、タブの番号（Ctrl+数字）で戻る）
    const tabNo = (await app.state()).tabs.findIndex((t) => t.file === 'vault/D.md') + 1;
    assert.ok(tabNo > 0, 'D のタブがありません');
    await app.key(`Ctrl+${tabNo}`);
    const s = await app.waitFor((s) => s.doc?.title === 'D', { message: 'D のタブに移れません' });
    const after = '[[新しい C]] の前 中の字 後 [[新しい C]] と [[新しい C]]\n追記\n';
    assert.equal(s.doc.text, after, '編集中の本文に当たっていない');
    const want = after.indexOf('中の字');
    assert.deepEqual(s.doc.selection, X([want, want + '中の字'.length], [0, 0]), `選択が「中の字」の所に残らない（${JSON.stringify(s.doc.selection)}。「中の字」は ${want}）`);
    // Ctrl+Z 1 回で、書き換えの前に戻る
    await app.key('Ctrl+Z');
    await app.waitFor((s) => s.doc.text === before + '追記\n', { message: 'Ctrl+Z 1 回で書き換えの前に戻りません' });
  });
});

// jade-rs で足したケース（Electron 版の foreign.test.js に無い）。外で消されたメモのタブに未保存の変更があるとき、
// 同じ名前の新しいメモを保存すると、前は新しい編集欄が「（新規 n）」の名前のまま残り、一覧からそのメモを開くと、
// 消された方の編集中の中身が出た（Electron 版は、メモごとに別の id で持つので混ざらない）
describe('（jade-rs）外で消されたメモと同じ名前の新しいメモ', () => {
  let app;
  before(async () => {
    app = await App.launch({ prefs: { previewTabs: false }, files: { 'X.md': 'X の本文\n', '別.md': '別の本文\n' } });
  });
  after(() => app?.kill());

  it('（jade-rs）消されたメモの未保存のタブを残したまま、同じ名前で保存した新しいメモを、一覧から開ける', async () => {
    await app.openMemo('X');
    await app.setDoc('X の編集中\n');
    await app.waitFor((s) => s.doc.dirty, { message: 'X が未保存になりません' });
    // ほかのアプリが X.md を消す。未保存の変更があるタブは残る
    unlinkSync(app.path('X.md'));
    await app.activate(false);
    await app.activate(true);
    await app.waitFor((s) => !s.memos.some((m) => m.file === 'vault/X.md'), { timeout: EXTERNAL_TIMEOUT, message: '消したことが一覧に出ません' });
    assert.ok((await app.state()).tabs.some((t) => t.file === 'vault/X.md' && t.dirty), '未保存のタブが残っていない');
    // 同じ名前の新しいメモを書いて保存する
    await app.key('Ctrl+N');
    await app.waitFor((s) => s.doc && s.doc.file !== 'vault/X.md', { message: '新しいメモが開きません' });
    await app.setDoc('X\n新しい本文\n');
    await app.key('Ctrl+S');
    await app.waitFile('X.md', (t) => t === 'X\n新しい本文\n', { message: '新しいメモを保存できません' });
    // 一覧の行に出るまで待つ（X の行が足されて「別」の行の場所が動くので、動いた後で押す）
    await app.waitFor((s) => s.rows.includes('memo:vault/X.md') && s.rows.includes('memo:vault/別.md'), {
      timeout: EXTERNAL_TIMEOUT,
      message: '新しいメモが一覧に出ません',
    });
    // 状態の rows は描くより先に変わるので、押す所の枠（前の描画のもの）がまだ古いことがある。古い枠を押すと、
    //   次の描画でそこへ来た X の行を押してしまう（負荷の高いときに 60 回中 8 回。rev/flake_open.mjs で確かめた）。
    //   描いた「別」の行の枠が、2 回の描画で動かなくなってから押す
    await waitUntil(async () => {
      const a = await app.bounds('row:memo:vault/別.md');
      await app.send('frame');
      await app.send('frame');
      const b = await app.bounds('row:memo:vault/別.md');
      return a?.visible && JSON.stringify(a.visible) === JSON.stringify(b?.visible);
    }, { message: '「別」の行の場所が落ち着きません' });
    // 別のメモへ移ってから、一覧から X を開くと、新しいメモ（保存した中身）が出る
    await app.openMemo('別');
    await app.openMemo('X');
    assert.equal(await app.doc(), X('X\n新しい本文\n', 'X の編集中\n'), '一覧から開くと、消された方の編集中の中身が出た');
  });

  // 前のケースの続き。前は、消された方のタブを押しても、同じ名前の新しいメモが出て、消された方の未保存の中身に戻れなかった
  // （タブを押したときに、ファイルの名前で編集欄を探していた）。起動し直すと、消された方の中身が新しいメモの上に未保存の変更として
  // 載った（下書きを、元のファイルの名前で覚えていた）。レビュー 14 の 5
  it('（jade-rs）消されたメモの未保存のタブを押すと、その中身が出る。起動し直しても、新しいメモには混ざらない', async () => {
    const tab = (await app.state()).tabs.findIndex((t) => t.file === 'vault/X.md' && t.dirty);
    assert.ok(tab >= 0, '消された方の未保存のタブがありません');
    await app.click(`#tab-l-${tab}`);
    await app.waitFor((s) => s.doc?.text === X('X の編集中\n', 'X\n新しい本文\n'), { message: '消された方のタブを押しても、その中身が出ません' });
    // 消された方のタブを保存すると、保存先は同じ名前（X.md。いまは新しいメモのファイル）なので、黙って上書きせず確かめる
    // （Electron 版も、開いた後に更新されたファイルへの保存は確かめる）。キャンセルすれば、新しいメモも消された方の中身も残る
    await app.key('Ctrl+S');
    const asked = await app.waitFor((s) => s.ask, { message: '消された方のタブを保存しても、上書きの確認が出ません' });
    assert.match(asked.ask.message, /他のアプリで更新されています/);
    assert.deepEqual(asked.ask.buttons, ['上書きする', 'キャンセル']);
    await app.answer('キャンセル');
    await app.waitFor((s) => !s.ask, { message: '確認の画面が閉じません' });
    assert.equal(app.file('X.md'), X('X\n新しい本文\n', 'X の編集中\n'), '消された方のタブの保存で、新しいメモを上書きした');
    const kept = await app.state();
    assert.equal(kept.doc.text, 'X の編集中\n', '消された方の中身が消えた');
    assert.equal(kept.doc.dirty, true, '消された方の中身が、保存したことになった');
    await app.restart();
    // 新しいメモは、保存した中身のまま（消された方の中身は載らない）
    await app.openMemo('別');
    await app.openMemo('X');
    const s = await app.state();
    assert.equal(s.doc.text, 'X\n新しい本文\n', '起動し直すと、新しいメモに消された方の中身が載った');
    assert.equal(s.doc.dirty, false, '起動し直すと、新しいメモが未保存になった');
    assert.equal(app.file('X.md'), 'X\n新しい本文\n');
  });
});

// jade-rs で足したケース（Electron 版の foreign.test.js に無い）。タブで開いているメモを一覧の行から開き直すと、前はカーソルが
// 頭に戻った。Electron 版は、そのタブの編集の状態（カーソル・選択）のまま出す（nav.js 136〜139 行の gotoMemo → openMemo →
// editor.js 92〜98 行の showEdit の loadDocState）
describe('（jade-rs）開いているメモを一覧から開き直す', () => {
  let app;
  before(async () => {
    app = await App.launch({ prefs: { previewTabs: false }, files: { 'C.md': 'C\n', 'D.md': 'D の本文 中の字 後\n' } });
  });
  after(() => app?.kill());

  it('（jade-rs）一覧の行から開き直しても、カーソル・選択はそのタブのまま', async () => {
    await app.openMemo('D');
    const at = (await app.doc()).indexOf('中の字');
    await app.select(at, at + '中の字'.length);
    await app.openMemo('C');
    await app.openMemo('D');
    assert.deepEqual((await app.state()).doc.selection, X([at, at + '中の字'.length], [0, 0]), '一覧から開き直すと、カーソルが頭に戻った');
  });
});
