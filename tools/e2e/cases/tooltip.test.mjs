// （jade-rs）マウスを乗せたときの吹き出し（Electron 版の title 属性。Chromium の吹き出し）の出し入れ。docs/ui-findings.md の 2・10。R180・R181
//   ・キーを打つ・ボタンを押すと消え、マウスがその要素から出るまで出し直さない（Chromium の吹き出しと同じ。打っている間も
//     残って、検索の「該当なし」の文や Ctrl+F の欄を隠していた）
//   ・吹き出しが出ている間に隣の要素へ移ると、初めの待ち（0.5 秒）を待たずに出す（OS の吹き出しの「出し直しの待ち」と同じ。
//     道具の帯を順に見ていくとき、1 つごとに 0.5 秒待っていた）
import assert from 'node:assert/strict';
import { describe, it, before, after, App, waitUntil } from '../lib.mjs';

// 今出ている吹き出しの文字（無ければ null）
async function shownTip(app) {
  const tip = (await app.elements('tooltip:')).find((e) => e.visible);
  return tip ? tip.id.slice('tooltip:'.length) : null;
}

// ms の間、吹き出しが 1 度も出ないこと（20ms ごとに見る）
async function staysHidden(app, ms, message) {
  const end = Date.now() + ms;
  while (Date.now() < end) {
    const tip = await shownTip(app);
    assert.equal(tip, null, `${message}（「${tip}」が出ました）`);
    await new Promise((r) => setTimeout(r, 20));
  }
}

// 要素の真ん中
async function center(app, name) {
  const { x, y, w, h } = await app.target(name);
  return { x: x + w / 2, y: y + h / 2 };
}

// 吹き出しの無い所（本文の欄の下の方）へマウスを出し、吹き出しが消えるまで待つ
async function moveAway(app) {
  await app.mouse('move', 900, 700);
  await waitUntil(async () => (await shownTip(app)) === null, { message: '吹き出しが消える' });
}

// 前のケースが途中で落ちても、検索の欄に残った字で一覧が絞られたままにしない
async function clearSearch(app) {
  if ((await app.state()).search === '') return;
  await app.openFilter();
  await app.key('Ctrl+A');
  await app.key('Backspace');
  await app.waitFor((s) => s.search === '', { message: '検索の欄が空に戻りません' });
}

describe('吹き出し', () => {
  let app;
  before(async () => {
    app = await App.launch({ files: { 'a.md': '# a\n\n本文 #会議\n', 'b.md': '# b\n' }, uiState: { sideTagsOpen: true } });
  });
  after(() => app?.kill());

  it('（jade-rs）キーを打つと吹き出しが消え、マウスがその要素から出るまで出し直さない', async () => {
    await app.openFilter();
    assert.ok(await app.tooltip('#search-field'), '検索の欄に吹き出しが出ません');
    const p = await center(app, '#search-field');
    await app.type('a');
    await waitUntil(async () => (await shownTip(app)) === null, { timeout: 1000, message: 'キーを打っても吹き出しが消えません' });
    // 同じ要素の中でマウスが少し動いても（手の揺れ）、出し直さない。初めの待ち（0.5 秒）より長く見る
    await app.mouse('move', p.x + 3, p.y);
    await staysHidden(app, 1200, '打った後、同じ要素の上で吹き出しが出直しました');
    // 要素から出て、乗せ直すと、また出る
    await moveAway(app);
    assert.ok(await app.tooltip('#search-field'), '乗せ直しても吹き出しが出ません');
    // 打った字を消して、一覧の絞り込みを戻す
    await app.key('Backspace');
    await app.waitFor((s) => s.search === '', { message: '検索の欄が空に戻りません' });
    await moveAway(app);
  });

  it('（jade-rs）右クリックでメニューを開いても、押したタグの行の吹き出しを出さない', async () => {
    await clearSearch(app);
    await moveAway(app);
    // タグの欄の行（id は tag-番号）。行に乗せると「tag:会議 で一覧を絞り込む…」の吹き出し
    const row = (await app.elements('tag-')).find((e) => /^tag-\d+$/.test(e.id) && e.visible);
    assert.ok(row, `タグの欄の行がありません（${(await app.elements('tag')).map((e) => e.id).join(' ')}）`);
    const name = `#${row.id}`;
    assert.ok(await app.tooltip(name), 'タグの行に吹き出しが出ません');
    await moveAway(app);
    // 乗せてすぐ（吹き出しが出るまでの 0.5 秒のうちに）右クリックする。押しても、出る前の待ちが残っていて、メニューの上に出た
    const p = await center(app, name);
    await app.mouse('move', p.x, p.y);
    await app.rightClick(name);
    await app.waitFor((s) => Object.keys(s.targets).some((k) => k.startsWith('menu:')), { message: 'タグのメニューが出ません' });
    // メニューは押した所を角にして開くので、行の上でメニューにかからない所（押した所の少し左）へ動かす
    await app.mouse('move', p.x - 12, p.y);
    await staysHidden(app, 1200, 'メニューを開いた後、押した行の吹き出しが出ました');
    await app.key('Escape');
    await moveAway(app);
  });

  it('（jade-rs）キーで出した欄がマウスの下に来ても、打った後はマウスを動かすまで吹き出しを出さない', async () => {
    await clearSearch(app);
    await moveAway(app);
    await app.openMemo('a');
    // Ctrl+F の「Aa」が出る所を測ってから閉じ、そこにマウスを置く（欄が無いので、本文の上）
    await app.key('Ctrl+F');
    const aa = await center(app, '#find-case');
    await app.key('Escape');
    await waitUntil(async () => !(await app.shown('#find-case')), { message: 'Ctrl+F の欄が閉じません' });
    await app.mouse('move', aa.x, aa.y);
    // 開き直すと「Aa」がマウスの下に来る。打つと欄の中身が変わり、Windows はマウスの下の物が変わったときに、
    //   同じ位置のマウスの動きを送る（マウスは動いていない）。Chromium は、キーの後はマウスが動くまで吹き出しを出さない
    await app.key('Ctrl+F');
    await app.target('#find-case');
    await app.type('本文');
    await app.mouse('move', aa.x, aa.y);
    await staysHidden(app, 1200, '打った後、マウスを動かしていないのに、マウスの下の吹き出しが出ました');
    // マウスを動かせば出る
    await app.mouse('move', aa.x + 2, aa.y);
    await waitUntil(async () => (await shownTip(app)) !== null, { timeout: 2000, message: 'マウスを動かしても吹き出しが出ません' });
    await app.key('Escape');
    await moveAway(app);
  });

  it('（jade-rs）吹き出しが出ている間に隣の要素へ移ると、待たずに出す', async () => {
    const first = await app.tooltip('#new-memo');
    assert.ok(first, '新規メモのボタンに吹き出しが出ません');
    const next = await center(app, '#new-folder');
    const t0 = Date.now();
    await app.mouse('move', next.x, next.y);
    await waitUntil(async () => {
      const tip = await shownTip(app);
      return tip !== null && tip !== first;
    }, { message: '隣のボタンの吹き出しが出ません' });
    const waited = Date.now() - t0;
    // 出し直しの待ちは 0.1 秒（初めの待ちは 0.5 秒）。描くまでと問い合わせの分を見て 0.35 秒まで
    assert.ok(waited < 350, `隣の吹き出しが出るまで ${waited}ms かかりました（初めの待ちと同じ）`);
    await moveAway(app);
  });
});
