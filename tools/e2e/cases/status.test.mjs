// Electron 版の test/e2e/status.test.js を書き起こしたもの。メモのステータス（frontmatter の status。一覧の印・右クリックと
// コマンドパレットでの切り替え・元に戻す・検索・タイトルの下の札・ステータスの欄）。
//   一覧の印・ステータスの欄・札の中身は、状態の status の段（app/e2e/areas/status.rs）で読む
import assert from 'node:assert/strict';
import { describe, it, before, after, App, known, X, waitUntil, EXTERNAL_TIMEOUT } from '../lib.mjs';

// ステータスの欄の行の id（Status::ALL の並び。side_panes.rs の ("status", s as usize)）
const PANE_ID = { active: '#status-0', 'on-hold': '#status-1', done: '#status-2', dropped: '#status-3' };

const st = async (app) => (await app.state()).status;

// 一覧のメモを右クリックして、ステータスの下の段から選ぶ（下の段は「ステータス」に乗せると出る）
async function pickStatus(app, file, label) {
  await app.rightClick(`row:memo:vault/${file}.md`);
  const item = await app.target('menu:ステータス');
  await app.mouse('move', item.x + item.w / 2, item.y + item.h / 2);
  const s = await app.waitFor((s) => s.targets[`menu:${label}`] || s.targets[`menu:✓ ${label}`], {
    message: `ステータスの下の段に「${label}」がありません`,
  });
  await app.click(s.targets[`menu:${label}`] ? `menu:${label}` : `menu:✓ ${label}`);
}

// 一覧に出ているメモの題（並べ替えて , でつなぐ）
const listed = (s) =>
  s.rows
    .filter((r) => r.startsWith('memo:'))
    .map((r) => r.replace(/^memo:vault\//, '').replace(/\.md$/, ''))
    .sort()
    .join(',');

describe('メモのステータス', () => {
  let app;
  before(async () => {
    app = await App.launch({
      files: {
        '進行.md': '---\nstatus: active\n---\n進行中の本文\n',
        '済み.md': '---\ntitle: 済み\nstatus: done\ntags: [a]\n---\n済んだ本文\n',
        'なし.md': 'ステータスの無い本文\n',
        '知らない.md': '---\nstatus: wip\n---\n知らない値の本文\n',
      },
      uiState: { sideStatusOpen: true },
    });
  });
  after(() => app?.kill());

  it('一覧のメモに、状態の印が出る。完了は薄くし、ステータスの無いメモ・知らない値のメモには出さない', async () => {
    assert.deepEqual((await st(app)).marks, X(['なし:-', '済み:done*', '知らない:-', '進行:active'], ['なし:-', '済み:done', '知らない:-', '進行:active']));
  });

  it('（jade-rs）状態の印は行の右端にそろい、名前の位置はステータスの無いメモと同じ。乗せると状態の名前が出る', async () => {
    const pos = {};
    for (const file of ['進行', '済み', 'なし']) {
      const r = await app.target(`row:memo:vault/${file}.md`);
      const els = (await app.elements('row-')).filter((e) => e.bounds[1] >= r.y - 1 && e.bounds[1] + e.bounds[3] <= r.y + r.h + 1);
      const at = (id) => els.find((e) => e.id === id)?.bounds;
      pos[file] = { title: Math.round(at('row-t')[0]), gap: at('row-st') && Math.round(r.x + r.w - at('row-st')[0] - at('row-st')[2]), st: at('row-st') };
    }
    assert.equal(pos['なし'].st, undefined);
    assert.equal(pos['進行'].gap, X(10, 0), '印が行の右端に無い');
    assert.equal(pos['進行'].gap, pos['済み'].gap);
    assert.equal(pos['進行'].title, pos['なし'].title, 'タイトルの位置がずれた');
    const [x, y, w, h] = pos['進行'].st;
    await app.mouse('move', x + w / 2, y + h / 2);
    await app.waitFor(async () => (await app.painted({ x: 0, y: 0, w: 4000, h: 4000 })).glyphs.filter((g) => g.font?.text === '進' && g.order > 0).length > 1, { message: '状態の名前の吹き出しが出ない' });
    await app.mouse('move', 700, 500);
  });

  it('サイドバーのステータスの欄に、使っている状態だけが件数つきで並び、押すと絞り込み、もう一度押すと外れる', async () => {
    assert.deepEqual((await st(app)).pane, ['進行中 1', '完了 1']);
    await app.click(PANE_ID.done);
    let s = await app.waitFor((s) => s.search === 'status:done', { message: '検索欄に status:done が入りません' });
    s = await app.waitFor((s) => listed(s) === '済み', { message: '絞り込まれません' });
    assert.deepEqual(s.status.pane, X(['進行中 1', '完了 1 *'], ['進行中 1', '完了 1']));
    // 別の状態を押すと、status: の条件だけが入れ替わる
    await app.click(PANE_ID.active);
    await app.waitFor((s) => s.search === 'status:active', { message: '条件が入れ替わりません' });
    await app.waitFor((s) => listed(s) === '進行', { message: '進行に絞り込まれません' });
    await app.click(PANE_ID.active);
    await app.waitFor((s) => s.search === '', { message: '絞り込みが外れません' });
    s = await app.waitFor((s) => listed(s) === 'なし,済み,知らない,進行', { message: '一覧が戻りません' });
    assert.equal(listed(s), 'なし,済み,知らない,進行');
  });

  it('右クリック →「ステータス」で変えると、status の行だけが書き換わり、一覧の印も変わる', async () => {
    await pickStatus(app, '済み', '保留');
    await app.waitFile('済み.md', (t) => t === X('---\ntitle: 済み\nstatus: on-hold\ntags: [a]\n---\n済んだ本文\n', 'x'));
    const s = await app.waitFor((s) => s.status.marks.includes('済み:on-hold'), { message: '一覧の印が変わりません' });
    assert.deepEqual(s.status.marks, ['なし:-', '済み:on-hold', '知らない:-', '進行:active']);
  });

  it('「元に戻す」で、変える前のステータスに戻る', async () => {
    await app.waitFor((s) => s.targets['notice:元に戻す'], { message: '「元に戻す」が出ません' });
    await app.click('notice:元に戻す');
    await app.waitFile('済み.md', (t) => t === X('---\ntitle: 済み\nstatus: done\ntags: [a]\n---\n済んだ本文\n', 'x'));
    await app.waitFor((s) => s.status.marks.includes('済み:done*'), { message: '一覧の印が戻りません' });
  });

  it('外してから「元に戻す」と、status の行が元の場所に戻る（frontmatter の項目の並びを変えない）', async () => {
    await pickStatus(app, '済み', 'なし');
    await app.waitFile('済み.md', (t) => t === '---\ntitle: 済み\ntags: [a]\n---\n済んだ本文\n');
    await app.waitFor((s) => s.targets['notice:元に戻す'], { message: '「元に戻す」が出ません' });
    await app.click('notice:元に戻す');
    await app.waitFile('済み.md', (t) => t === X('---\ntitle: 済み\nstatus: done\ntags: [a]\n---\n済んだ本文\n', 'x'));
  });

  it('frontmatter の無いメモに付けると frontmatter ができ、外すと frontmatter ごと消える', async () => {
    await pickStatus(app, 'なし', '進行中');
    await app.waitFile('なし.md', (t) => t === X('---\nstatus: active\n---\nステータスの無い本文\n', 'x'));
    await pickStatus(app, 'なし', 'なし');
    await app.waitFile('なし.md', (t) => t === 'ステータスの無い本文\n');
  });

  it('コマンドパレットでも変えられる。本文に未保存の変更があっても、ファイルの本文と編集中の本文はそのまま', async () => {
    await app.openMemo('進行');
    const doc = await app.doc();
    await app.setDoc(`${doc}未保存の追記`, doc.length + '未保存の追記'.length);
    await app.command('このメモのステータス: 完了');
    await app.waitFile('進行.md', (t) => t === X('---\nstatus: done\n---\n進行中の本文\n', 'x'));
    assert.equal(await app.doc(), '進行中の本文\n未保存の追記', '編集中の本文が変わった');
    // 続けて保存すると、変えたステータスと追記の両方が入る
    await app.key('Ctrl+S');
    await app.waitFile('進行.md', (t) => t === '---\nstatus: done\n---\n進行中の本文\n未保存の追記');
  });

  it('検索の status: で絞り込める（値でも名前でも。- で除外）', async () => {
    const found = async (q, want) => {
      await app.click('#search-field');
      await app.key('Ctrl+A');
      if (q) await app.type(q);
      else await app.key('Backspace');
      const s = await app.waitFor((s) => s.search === q && (listed(s) || '(なし)') === want, { message: `${q} の絞り込みが ${want} になりません` });
      return listed(s) || '(なし)';
    };
    assert.equal(await found('status:done', '済み,進行'), X('済み,進行', '済み'));
    assert.equal(await found('status:完了', '済み,進行'), '済み,進行');
    assert.equal(await found('-status:done', 'なし,知らない'), 'なし,知らない');
    assert.equal(await found('status:active', '(なし)'), '(なし)');
    await found('', 'なし,済み,知らない,進行');
  });

  it(
    '閲覧専用のタブのメモは、ステータスを変えられない（右クリックにもコマンドパレットにも出さない）',
    async () => {
        await app.openMemo('済み');
        await app.key('Ctrl+Shift+E');
        await app.waitFor((s) => s.doc?.locked, { message: '閲覧専用になりません' });
        await app.rightClick('row:memo:vault/済み.md');
        const menu = await app.waitFor((s) => Object.keys(s.targets).some((k) => k.startsWith('menu:')), { message: '右クリックのメニューが出ません' });
        assert.equal(Object.keys(menu.targets).some((k) => k.startsWith('menu:ステータス')), false, '右クリックにステータスがある');
        await app.key('Escape');
        await app.key('Ctrl+Shift+P');
        await app.type('このメモのステータス');
        const s = await app.waitFor((s) => s.quick?.includes('このメモのステータス') && s.palette, { message: 'パレットに語が入りません' });
        assert.equal(s.palette.items.some((i) => i.t.includes('このメモのステータス')), X(false, true), 'パレットに「このメモのステータス」が出ている');
        await app.key('Escape');
        await app.key('Ctrl+Shift+E');
    },
  );
});

describe('タイトルの下のステータスの札', () => {
  let app;
  before(async () => {
    app = await App.launch({
      files: {
        '札.md': '---\nstatus: active\ntags: [a]\n---\n札の本文\n',
        '無し.md': '無しの本文\n',
        '空.md': '空の本文\n',
      },
    });
  });
  after(() => app?.kill());

  const waitChip = (want, message, timeout) => app.waitFor((s) => s.status.chip === want, { message, timeout });
  // 押せない札: 押してもファイルが変わらない（変わるのを短く待って、変わらなければ通る）
  async function chipDoesNothing(file, text) {
    await app.click('#status-chip');
    const changed = await app.waitFile(file, (t) => t !== text, { timeout: 1500 }).then(() => true, () => false);
    assert.equal(changed, false, '押せない札を押すと、ステータスが変わった');
  }
  // 札を押して、出たメニューから選ぶ（Electron 版は札を押すとメニュー。jade-rs は押すたびに次の状態へ進む）
  async function pickFromChip(label) {
    await app.click('#status-chip');
    const s = await app.waitFor((s) => Object.keys(s.targets).some((k) => k.startsWith('menu:')), { timeout: 2000, message: '札を押してもメニューが出ません' });
    // s.targets の並びは決まっていないので、上から順に並べる
    const items = Object.keys(s.targets)
      .filter((k) => k.startsWith('menu:'))
      .sort((a, b) => s.targets[a][1] - s.targets[b][1])
      .map((k) => k.slice(5));
    await app.click(s.targets[`menu:${label}`] ? `menu:${label}` : `menu:✓ ${label}`);
    return items;
  }

  it('ステータスのあるメモは、タグの並びの先頭に、状態の名前の札を出す', async () => {
    await app.openMemo('札');
    await waitChip(X('進行中', '完了'), '札が出ません');
    const s = await app.state();
    assert.equal(s.status.row[0], '進行中', '札がタグの並びの先頭にありません');
    const chip = await app.target('#status-chip');
    const tag = await app.target('#tag-add');
    assert.ok(chip.x < tag.x, '札がタグの並びの先頭にありません');
  });

  it(
    '札を押すと 4 つと「なし」のメニューが出て（今の状態に ✓）、選ぶとすぐファイルに書き、札も一覧の印も変わる',
    async () => {
      const items = await pickFromChip(X('完了', '保留'));
      assert.deepEqual(items, ['✓ 進行中', '保留', '完了', '中止', 'なし']);
      await app.waitFile('札.md', (t) => t === '---\nstatus: done\ntags: [a]\n---\n札の本文\n');
      await waitChip('完了', '札が変わりません');
      await app.waitFor((s) => s.status.marks.includes('札:done*'), { message: '一覧の印が変わりません' });
    },
  );

  it('「元に戻す」で、札も元に戻る', async () => {
    // 前のケースのメニューは出ないので、札を押して変えたところから始める（押すと進行中 → 保留）
    const before = await app.state();
    if (before.status.chip === '進行中') {
      await app.key('Escape');
      await app.click('#status-chip');
      await app.waitFile('札.md', (t) => t === '---\nstatus: on-hold\ntags: [a]\n---\n札の本文\n');
    }
    await app.waitFor((s) => s.targets['notice:元に戻す'], { message: '「元に戻す」が出ません' });
    await app.click('notice:元に戻す');
    await app.waitFile('札.md', (t) => t === X('---\nstatus: active\ntags: [a]\n---\n札の本文\n', 'x'));
    await waitChip('進行中', '元に戻しても札が戻りません');
  });

  it('右クリック・コマンドパレットで変えても、札が追いつく', async () => {
    await app.command('このメモのステータス: 保留');
    await waitChip(X('保留', '完了'), 'コマンドパレットで変えても札が変わりません');
    await app.command('このメモのステータス: 進行中');
    await waitChip('進行中', '札が戻りません');
  });

  it('ほかのアプリで書き換えても、札が追いつく', async () => {
    app.write('札.md', '---\nstatus: dropped\ntags: [a]\n---\n札の本文\n');
    await waitChip(X('中止', '完了'), '外の書き換えに札が追いつきません', EXTERNAL_TIMEOUT);
  });

  it(
    '「なし」を選ぶと status の行を消し、ステータスの札は消える',
    async () => {
      await pickFromChip(X('なし', '完了'));
      await app.waitFile('札.md', (t) => t === '---\ntags: [a]\n---\n札の本文\n');
      await waitChip(null, '札が消えません');
    },
  );

  it('Vault にステータスのあるメモが 1 つも無ければ、「+ ステータス」は出さない（ステータスを使わない人の、全メモのノイズにしない）', async () => {
    // 前のケースは札から外せないので、パレットで外したところから始める
    if ((await app.state()).status.chip) {
      await app.command('このメモのステータスを外す');
      await app.waitFile('札.md', (t) => t === '---\ntags: [a]\n---\n札の本文\n');
    }
    let s = await app.waitFor((s) => s.status.chip === null, { message: '札が消えません' });
    assert.deepEqual(s.status.row, X(['#a', '+ タグ'], ['+ ステータス', '#a', '+ タグ']));
    await app.openMemo('無し');
    s = await app.waitFor((s) => s.doc?.title === '無し', { message: '開けません' });
    assert.deepEqual(s.status.row, ['+ タグ']);
  });

  it('ほかのアプリで、開いていないメモにステータスを付けた・外したときも、「+ ステータス」の有無が追いつく', async () => {
    app.write('空.md', '---\nstatus: active\n---\n空の本文\n');
    await app.waitFor((s) => s.status.add === X(true, null), { timeout: EXTERNAL_TIMEOUT, message: '外で付けても「+ ステータス」が出ません' });
    app.write('空.md', '空の本文\n');
    await app.waitFor((s) => s.status.add === false, { timeout: EXTERNAL_TIMEOUT, message: '外で外しても「+ ステータス」が消えません' });
  });

  // 「+ タグ」を押して、タグの入力欄を開く（外の書き換えの直後でも、click は描き直しを済ませてから押す所を読む。app/e2e/mod.rs の settle）
  async function openTagAdd() {
    await app.click('#tag-add');
    await app.waitFor((s) => s.status.tag_input !== null, { message: 'タグの入力欄が出ません' });
  }

  it('タグを打っている途中に、ほかのアプリでほかのメモが変わっても、打ちかけの文字は消えない', async () => {
    // 前のケースで開いた「無し」のまま始める（このケースだけを回すときは、ここで開く）
    if ((await app.state()).doc?.title !== '無し') {
      await app.openMemo('無し');
      await app.waitFor((s) => s.doc?.title === '無し', { message: '開けません' });
    }
    await openTagAdd();
    await app.type('打ちかけ');
    // 取り込んだかは、空の一覧の印で見る（前のケースによらず決まる）
    app.write('空.md', '---\nstatus: active\n---\n空の本文\n');
    await app.waitFor((s) => s.status.marks.includes('空:active'), { timeout: EXTERNAL_TIMEOUT, message: '外の書き換えが取り込まれません' });
    assert.equal((await st(app)).tag_input, X('打ちかけ', ''));
    await app.key('Escape');
    app.write('空.md', '空の本文\n');
    await app.waitFor((s) => s.status.marks.includes('空:-'), { timeout: EXTERNAL_TIMEOUT, message: '外の書き換えが取り込まれません' });
  });

  it('タグ欄のボタン（札・「+ タグ」）にフォーカスが残っていても、「+ ステータス」の有無は追いつく（守るのは打ちかけの入力欄だけ）', async () => {
    // jade-rs のタグ欄のボタンはフォーカスを持たない。「+ タグ」を押して入力欄を閉じた後の状態で確かめる。
    await app.waitFor((s) => s.status.add === false && s.status.row?.at(-1) === '+ タグ', { message: 'タグ欄が落ち着きません' });
    await openTagAdd();
    await app.key('Escape');
    await app.waitFor((s) => s.status.tag_input === null, { message: 'タグの入力欄が閉じません' });
    app.write('空.md', '---\nstatus: active\n---\n空の本文\n');
    await app.waitFor((s) => s.status.add === X(true, null), { timeout: EXTERNAL_TIMEOUT, message: 'ボタンにフォーカスがあると「+ ステータス」が追いつきません' });
    app.write('空.md', '空の本文\n');
    await app.waitFor((s) => s.status.pane === null, { timeout: EXTERNAL_TIMEOUT, message: '外の書き換えが取り込まれません' });
  });

  it(
    'ステータスを使っていれば、ステータスの無いメモに「+ ステータス」を出し、押すとメニューから付けられる',
    async () => {
      await app.openMemo('札');
      await app.command('このメモのステータス: 進行中');
      await waitChip('進行中', '札が出ません');
      await app.openMemo('無し');
      await app.waitFor((s) => s.doc?.title === '無し' && s.status.add, { message: '「+ ステータス」が出ません' });
      assert.equal((await st(app)).chip, null);
      await app.click('#status-chip');
      await app.waitFor((s) => s.targets['menu:保留'], { timeout: 2000, message: '「+ ステータス」を押してもメニューが出ません' });
      await app.click(X('menu:保留', 'menu:完了'));
      await app.waitFile('無し.md', (t) => t === '---\nstatus: on-hold\n---\n無しの本文\n');
      await waitChip('保留', '付けても札が出ません');
    },
  );

  it('閲覧専用のタブでは、札は見せるが押せない。「+ ステータス」も出さない', async () => {
    // 前のケースは「+ ステータス」でメニューを出せないので、パレットで保留を付けたところから始める
    let s = await app.state();
    if (s.doc?.title !== '無し' || s.status.chip !== '保留') {
      await app.key('Escape');
      await app.openMemo('無し');
      await app.command('このメモのステータス: 保留');
      await app.waitFile('無し.md', (t) => t === '---\nstatus: on-hold\n---\n無しの本文\n');
    }
    await app.key('Ctrl+Shift+E');
    await waitChip(X('保留!', '保留'), '閲覧専用で、押せない札になりません');
    await chipDoesNothing('無し.md', '---\nstatus: on-hold\n---\n無しの本文\n');
    await app.openMemo('空'); // ステータスもタグも無いメモ
    await app.waitFor((s) => s.doc?.title === '空' && s.status.add, { message: '「+ ステータス」が出ません' });
    await app.key('Ctrl+Shift+E');
    // ステータスもタグも見せないので、欄ごと隠れる
    await app.waitFor((s) => s.status.row === null, { message: '閲覧専用なのに「+ ステータス」が出ます' });
    await app.key('Ctrl+Shift+E');
    await app.openMemo('無し');
    await app.key('Ctrl+Shift+E');
    await waitChip('保留', '閲覧専用を外しても、押せる札に戻りません');
  });

  it('共有モード中も、札は見せるが押せない', async () => {
    await app.key('F5');
    await app.waitFor((s) => s.share?.sharing, { message: '共有モードになりません' });
    await waitChip(X('保留!', '保留'), '共有モード中に、押せない札になりません');
    await chipDoesNothing('無し.md', '---\nstatus: on-hold\n---\n無しの本文\n');
    await app.key('F5');
    await app.waitFor((s) => !s.share?.sharing, { message: '共有モードが終わりません' });
    await waitChip('保留', '共有モードを終えても、押せる札に戻りません');
  });
});

describe('ステータスの欄（ステータスを使っていないとき）', () => {
  let app;
  before(async () => {
    app = await App.launch({ files: { 'a.md': '本文 #tag\n', 'b.md': '---\nstatus: wip\n---\n知らない値\n' } });
  });
  after(() => app?.kill());

  it('ステータスのあるメモが無ければ、欄ごと出さない。付けると出て、外すと消える', async () => {
    assert.equal((await st(app)).pane, null);
    assert.equal(await app.shown('#status-head'), false);
    await app.openMemo('a');
    await app.command('このメモのステータス: 保留');
    await app.waitFor((s) => s.status.pane?.[0]?.startsWith(X('保留', '進行中')), { message: 'ステータスの欄が出ません' });
    await app.command('このメモのステータスを外す');
    await app.waitFor((s) => s.status.pane === null, { message: 'ステータスの欄が消えません' });
  });
});

// jade-rs で足したケース（Electron 版の E2E には無い。表には行を足さない）
describe('ステータスの札（jade-rs で足したケース）', () => {
  let app;
  before(async () => {
    app = await App.launch({
      files: {
        '左.md': '---\nstatus: active\n---\n左の本文\n',
        '右.md': '---\nstatus: on-hold\n---\n右の本文\n',
      },
    });
  });
  after(() => app?.kill());

  it('（jade-rs）分割表示でも、札のメニューは押した札の下に出る', async () => {
    await app.openMemo('左');
    await app.waitFor((s) => s.doc?.title === '左', { message: '左のメモが開きません' });
    await app.command('画面を右に分割');
    await app.openMemo('右');
    // 両方のペインに札が出るまで待つ
    const chips = await waitUntil(
      async () => {
        const list = (await app.elements('status-chip')).filter((e) => e.id === 'status-chip' && e.visible);
        return list.length === 2 ? list.map((e) => e.bounds).sort((a, b) => a[0] - b[0]) : null;
      },
      { message: '両方のペインに札が出ません' },
    );
    // 左の札を押す
    const [left, right] = chips;
    const target = X(left, right);
    await app.clickAt(target[0] + target[2] / 2, target[1] + target[3] / 2);
    const s = await app.waitFor((s) => Object.keys(s.targets).some((k) => k.startsWith('menu:')), { message: '札のメニューが出ません' });
    const xs = Object.entries(s.targets)
      .filter(([k]) => k.startsWith('menu:'))
      .map(([, b]) => b[0]);
    const menuX = Math.min(...xs);
    assert.ok(Math.abs(menuX - left[0]) < 40, `メニューが押した札の下に無い（札 x=${left[0]}・メニュー x=${menuX}・右の札 x=${right[0]}）`);
    await app.key('Escape');
  });
});

// （jade-rs）書いた後の読み直しが終わる前に「元に戻す」を押しても戻る（-Repeat で見つかった。大きい Vault では読み直しが遅い）
describe('メモのステータス（読み直しが遅いとき）', () => {
  let app;
  before(async () => {
    app = await App.launch({
      files: {
        '済み.md': '---\ntitle: 済み\nstatus: done\ntags: [a]\n---\n済んだ本文\n',
        '先に札.md': '---\ntags: [a]\n---\n先に札の本文\n',
        '先にタグ.md': '---\ntags: [a]\n---\n先にタグの本文\n',
        '開かない.md': '---\ntags: [a]\n---\n開かない本文\n',
        'タグ元.md': '---\ntags: [a]\n---\n本文 #old\n',
        'リンク元.md': '---\ntags: [a]\n---\n[[リンク先]] を見る\n',
        'リンク先.md': 'リンク先の本文\n',
      },
      uiState: { sideTagsOpen: true },
      // 起動の後の読み直しを 3 秒遅らせる（書いた後、一覧が古いままの間に押す）
      env: { JADE_E2E_SLOW_RELOAD_MS: '3000' },
    });
  });
  after(() => app?.kill());

  it('（jade-rs）ステータスを外してすぐ「元に戻す」と、読み直しを待たずに戻る（「その後に変えられている」と断らない）', async () => {
    await pickStatus(app, '済み', 'なし');
    await app.waitFile('済み.md', (t) => t === '---\ntitle: 済み\ntags: [a]\n---\n済んだ本文\n');
    await app.waitFor((s) => s.targets['notice:元に戻す'], { message: '「元に戻す」が出ません' });
    await app.click('notice:元に戻す');
    // 読み直し（3 秒）が終わる前に戻っていること
    await app.waitFile('済み.md', (t) => t === X('---\ntitle: 済み\nstatus: done\ntags: [a]\n---\n済んだ本文\n', 'x'), { timeout: 2000 });
    const s = await app.state();
    assert.ok(!(s.notices ?? []).some((t) => String(t).includes('変えられているため')), `断るお知らせが出た: ${JSON.stringify(s.notices)}`);
  });

  // タイトルの下のタグ欄で、タグを 1 つ足す
  async function addTag(name) {
    await app.click('#tag-add');
    await app.waitFor((s) => s.status.tag_input !== null, { message: 'タグの入力欄が出ません' });
    await app.type(name);
    await app.key('Enter');
  }
  // 読み直し（3 秒）が終わる前に、ディスクのファイルに両方の変更が残っていること（落ちたときは、今の中身を出す）
  async function waitBoth(file, want) {
    await app.waitFile(file, (t) => t === X(want, 'x'), { timeout: 2000 }).catch(() => {});
    assert.equal(app.file(file), X(want, 'x'), `${file} に、続けて変えた両方が残っていません`);
  }

  it('（jade-rs）ステータスを変えて、読み直しが終わる前にタグを足しても、ステータスは消えない', async () => {
    await app.openMemo('先に札');
    await app.waitFor((s) => s.doc?.title === '先に札', { message: '開けません' });
    await app.command('このメモのステータス: 完了');
    await app.waitFile('先に札.md', (t) => t === '---\ntags: [a]\nstatus: done\n---\n先に札の本文\n');
    await addTag('b');
    await waitBoth('先に札.md', '---\ntags: [a, b]\nstatus: done\n---\n先に札の本文\n');
  });

  it('（jade-rs）タグを足して、読み直しが終わる前にステータスを変えても、足したタグは消えない', async () => {
    await app.openMemo('先にタグ');
    await app.waitFor((s) => s.doc?.title === '先にタグ', { message: '開けません' });
    await addTag('b');
    await app.waitFile('先にタグ.md', (t) => t === '---\ntags: [a, b]\n---\n先にタグの本文\n');
    await app.command('このメモのステータス: 完了');
    await waitBoth('先にタグ.md', '---\ntags: [a, b]\nstatus: done\n---\n先にタグの本文\n');
  });

  it('（jade-rs）開いていないメモのステータスを続けて変えても、他のアプリでの更新と見なさない', async () => {
    await pickStatus(app, '開かない', '進行中');
    await app.waitFile('開かない.md', (t) => t === '---\ntags: [a]\nstatus: active\n---\n開かない本文\n');
    await pickStatus(app, '開かない', '完了');
    await waitBoth('開かない.md', '---\ntags: [a]\nstatus: done\n---\n開かない本文\n');
    const s = await app.state();
    assert.ok(!(s.notices ?? []).some((t) => String(t).includes('他のアプリで更新されています')), `食い違いと知らせた: ${JSON.stringify(s.notices)}`);
  });

  // R86: タグの名前の変更・リンクの書き換えも、一覧の古い中身から作らない（直前のステータスを消さず、食い違いとも断らない）
  it('（jade-rs）ステータスを変えて、読み直しが終わる前にタグの名前を変えても、ステータスは残り、タグも書き換わる', async () => {
    await pickStatus(app, 'タグ元', '完了');
    await app.waitFile('タグ元.md', (t) => t === '---\ntags: [a]\nstatus: done\n---\n本文 #old\n');
    await app.rightClick(await app.area('tagrename', 'row', { tag: 'old' }));
    await app.waitFor((s) => s.targets['menu:タグの名前を変える…'], { timeout: 2000, message: 'タグの行の右クリックでメニューが出ない' });
    await app.click('menu:タグの名前を変える…');
    await app.waitFor((s) => s.tagrename.dialog, { message: '確認の画面が開かない' });
    await app.key('Ctrl+A');
    await app.type('new');
    await app.waitFor((s) => s.tagrename.dialog?.to === 'new', { message: '名前の欄に new が入らない' });
    await app.click('#tr-apply');
    await waitBoth('タグ元.md', '---\ntags: [a]\nstatus: done\n---\n本文 #new\n');
    const s = await app.state();
    assert.ok(!(s.notices ?? []).some((t) => String(t).includes('他のアプリで更新されています')), `食い違いと知らせた: ${JSON.stringify(s.notices)}`);
    // 書き戻した後の読み直しが終わるまで、処理中の箱が出ている
    await app.waitFor((s) => s.modal === null, { timeout: EXTERNAL_TIMEOUT, message: '処理中の箱が閉じない' });
  });

  it('（jade-rs）その後に「元に戻す」と、タグは元に戻り、直前のステータスは残る', async () => {
    // 前のケースの後（読み直しは済んでいる）。元に戻すのは、書き換える前の中身（ディスクの中身から作った計画の「前」）
    await app.waitFor((s) => s.targets['notice:元に戻す'], { message: '「元に戻す」が出ていない' });
    await app.click('notice:元に戻す');
    await app.waitFile('タグ元.md', (t) => t !== '---\ntags: [a]\nstatus: done\n---\n本文 #new\n', { timeout: EXTERNAL_TIMEOUT }).catch(() => {});
    assert.equal(app.file('タグ元.md'), X('---\ntags: [a]\nstatus: done\n---\n本文 #old\n', 'x'), '元に戻すと、直前のステータスが消えた');
    await app.waitFor((s) => s.modal === null, { timeout: EXTERNAL_TIMEOUT, message: '処理中の箱が閉じない' });
  });

  it('（jade-rs）ステータスを変えて、読み直しが終わる前にリンク先の名前を変えても、ステータスは残り、リンクも書き換わる', async () => {
    // 前のケースが落ちたときに残る処理中の箱（読み直しまで出る）が閉じてから始める
    await app.waitFor((s) => s.modal === null, { timeout: EXTERNAL_TIMEOUT, message: '処理中の箱が閉じない' });
    await pickStatus(app, 'リンク元', '完了');
    await app.waitFile('リンク元.md', (t) => t === '---\ntags: [a]\nstatus: done\n---\n[[リンク先]] を見る\n');
    await app.openMemo('リンク先');
    await app.waitFor((s) => s.doc?.title === 'リンク先', { message: '開けません' });
    await app.click('title');
    await app.key('Ctrl+A');
    await app.type('リンク先2');
    await app.key('Ctrl+S');
    await app.waitFor((s) => s.ask, { message: 'リンクを書き換えるかの確認が出ない' });
    await app.answer('リンクを書き換える');
    await waitBoth('リンク元.md', '---\ntags: [a]\nstatus: done\n---\n[[リンク先2]] を見る\n');
    const s = await app.state();
    assert.ok(!(s.notices ?? []).some((t) => String(t).includes('他のアプリで更新されています')), `食い違いと知らせた: ${JSON.stringify(s.notices)}`);
    await app.waitFor((s) => s.modal === null, { timeout: EXTERNAL_TIMEOUT, message: '処理中の箱が閉じない' });
  });

  it('（jade-rs）リンクを書き換えた直後（読み直しの前）にステータスを変えても、書き換えたリンクは残る', async () => {
    await pickStatus(app, 'リンク元', '進行中');
    await waitBoth('リンク元.md', '---\ntags: [a]\nstatus: active\n---\n[[リンク先2]] を見る\n');
    const s = await app.state();
    assert.ok(!(s.notices ?? []).some((t) => String(t).includes('他のアプリで更新されています')), `食い違いと知らせた: ${JSON.stringify(s.notices)}`);
  });
});
