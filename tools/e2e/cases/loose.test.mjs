// フォルダの外の Markdown（app/loose.rs）。jade-rs だけの機能。
//   エクスプローラーから本文・題・タブの帯・ホーム画面に .md を落とすと、写さずに、その場所のままタブで開く。
//   Shift を押しながら落とすと、今までどおりリンクを入れる。
//   保存・ほかのアプリの更新との食い違い・下書きは、フォルダの中のメモと同じに守る（本文を失わない）
import assert from 'node:assert/strict';
import { mkdirSync, readFileSync, writeFileSync, unlinkSync, renameSync, existsSync, readdirSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { describe, it, before, after, App, X, withApp, waitUntil } from '../lib.mjs';

// 一時フォルダの中の、開いているフォルダ（roots）の外のファイル
const outer = (app, rel) => join(app.dir, 'outer', rel);
const put = (app, rel, text) => {
  mkdirSync(dirname(outer(app, rel)), { recursive: true });
  writeFileSync(outer(app, rel), text);
  return outer(app, rel);
};
const read = (app, rel) => readFileSync(outer(app, rel), 'utf8');

// エクスプローラーから持ってきて、target の真ん中に落とす
async function drop(app, target, paths, { shift = false } = {}) {
  await app.target(target);
  await app.area('sidebar', 'file_drag', { kind: 'enter', target, paths });
  await app.area('sidebar', 'file_drag', { kind: 'move', target });
  await app.area('sidebar', 'file_drag', { kind: 'drop', target, shift });
}
// 本文の文字を押す。開いた直後は、リンクの記号が隠れて位置が動くので、2 回続けて同じ位置になってから押す（foreign の clickLink と同じ）
async function clickText(app, text) {
  const from = (await app.doc()).indexOf(text);
  const range = () => app.area('share', 'range', { from, to: from + text.length });
  const b = await waitUntil(
    async () => {
      const r = await range();
      await app.state();
      const again = await range();
      return r && again && r.w > 0 && r.x === again.x && r.y === again.y ? r : null;
    },
    { message: `「${text}」が描かれません` },
  );
  await app.clickAt(b.x + b.w / 2, b.y + b.h / 2);
}
// フォルダを 1 つも開いていない起動。一覧を読まないので、ようこそ画面を描いたら済んだとみなす
const noRoots = (a) => {
  put(a, 'memo.md', '外\n');
  a.readyWhen = (s) => s.home?.mode != null || !!s.doc;
};
// 前に出ているタブの題と本文
const shows = (title, body) => (s) => s.doc?.title === title && s.doc.text === body;

describe('フォルダの外の Markdown', () => {
  let app;
  before(async () => {
    app = await App.launch({
      files: { '中.md': '中の本文\n', '別.md': '別の本文\n' },
      beforeStart: (a) => {
        put(a, 'memo.md', '外の本文\n');
        put(a, 'links/a.md', '一行目\n[次](b.md)\n');
        put(a, 'links/b.md', '次の本文\n');
      },
    });
  });
  after(() => app?.close());

  it('（jade-rs）本文に .md を落とすと、リンクを入れずに、その場所のまま開く', async () => {
    await app.openMemo('中');
    await drop(app, '#main', [outer(app, 'memo.md')]);
    await app.waitFor(shows('memo', X('外の本文\n', '')), { message: '外のメモが前に出る' });
    assert.equal(app.file('中.md'), '中の本文\n');
    assert.deepEqual(app.ls().filter((f) => f.endsWith('.md')).sort(), ['中.md', '別.md'], '写していない');
  });

  it('（jade-rs）書いて Ctrl+S で、元の場所のファイルに保存する', async () => {
    await app.select(0);
    await app.type('追記 ');
    await app.key('Ctrl+S');
    await waitUntil(() => read(app, 'memo.md') === X('追記 外の本文\n', ''), { message: '元の場所に保存する' });
    await app.waitFor((s) => !s.doc.dirty, { message: '保存済みになる' });
  });

  it('（jade-rs）保存していない間に外で書き換わったら、上書きせずに聞く', async () => {
    await app.type('手元 ');
    writeFileSync(outer(app, 'memo.md'), 'ほかのアプリの本文\n');
    await app.key('Ctrl+S');
    await app.waitFor((s) => !!s.ask, { message: '上書きするかを聞く' });
    assert.equal(read(app, 'memo.md'), X('ほかのアプリの本文\n', ''));
    await app.key('Escape');
    await app.waitFor((s) => !s.ask && s.doc.dirty, { message: '手元の本文が未保存のまま残る' });
    await app.key('Ctrl+Shift+S');
    await waitUntil(() => read(app, 'memo.md').includes('手元 '), { message: '上書きを選べば保存する' });
  });

  it('（jade-rs）未保存でなければ、窓に戻ったときに外の書き換えを読む', async () => {
    await app.waitFor((s) => !s.doc.dirty);
    await new Promise((r) => setTimeout(r, 30));
    writeFileSync(outer(app, 'memo.md'), '外で直した\n');
    await app.activate(false);
    await app.activate(true);
    await app.waitFor(shows('memo', X('外で直した\n', '')), { message: '新しい中身になる' });
  });

  it('（jade-rs）同じファイルをもう一度落としても、タブは増えない', async () => {
    await app.openMemo('別');
    await drop(app, 'title', [outer(app, 'memo.md')]);
    await app.waitFor(shows('memo', '外で直した\n'), { message: '題の上に落としても開く' });
    const tabs = (await app.state()).tabs.filter((t) => t.file.endsWith('/memo.md'));
    assert.equal(tabs.length, X(1, 2));
  });

  it('（jade-rs）開いているフォルダの中の .md を落とすと、いつものメモとして開く', async () => {
    await drop(app, '#main', [app.path('中.md')]);
    const s = await app.waitFor(shows('中', '中の本文\n'), { message: '中のメモが前に出る' });
    assert.equal(s.doc.file, X('vault/中.md', ''));
  });

  it('（jade-rs）Shift を押しながら落とすと、リンクを入れる', async () => {
    await drop(app, '#main', [outer(app, 'memo.md')], { shift: true });
    await app.waitFor((s) => s.doc.title === '中' && s.doc.text.includes(X('[memo.md](<file:///', '無い')), { message: 'リンクが入る' });
    await app.key('Ctrl+Z');
    await app.waitFor((s) => s.doc.text === '中の本文\n');
  });

  it('（jade-rs）外のメモの [文字](相対.md) は、隣の .md を開く', async () => {
    await drop(app, '#main', [outer(app, 'links/a.md')]);
    await app.waitFor((s) => shows('a', '一行目\n[次](b.md)\n')(s) && s.focus === 'editor');
    await clickText(app, '次');
    await app.waitFor(shows('b', X('次の本文\n', '')), { message: '隣のメモが開く' });
  });

  it('（jade-rs）外のメモの無い [[リンク]] は、外のフォルダにファイルを作らない', async () => {
    await app.setDoc('一行目\n[[まだ無い]]\n', 0);
    await clickText(app, 'まだ無い');
    await app.waitFor((s) => (s.notice ?? '').includes(X('フォルダの外', '無い')), { message: '作れない理由を知らせる' });
    assert.deepEqual(readdirSync(outer(app, 'links')).sort(), ['a.md', 'b.md']);
  });
});

describe('フォルダの外の Markdown の復元', () => {
  it('（jade-rs）起動し直しても、外のメモのタブと未保存の本文が戻る', () =>
    withApp({ files: { '中.md': '中\n' }, beforeStart: (a) => put(a, 'memo.md', '外\n') }, async (app) => {
      await app.openMemo('中');
      await drop(app, '#main', [outer(app, 'memo.md')]);
      await app.waitFor(shows('memo', '外\n'));
      await app.select(0);
      await app.type('未保存 ');
      await app.waitFor((s) => s.doc.dirty);
      await app.restart();
      await app.waitFor(shows('memo', X('未保存 外\n', '')), { message: '未保存の本文が戻る' });
      assert.equal(read(app, 'memo.md'), '外\n', '勝手に保存しない');
      await app.key('Ctrl+S');
      await waitUntil(() => read(app, 'memo.md') === '未保存 外\n', { message: '元の場所に保存できる' });
    }));

  it('（jade-rs）終わっている間に外で書き換わっていたら、保存のときに上書きしない', () =>
    withApp({ files: { '中.md': '中\n' }, beforeStart: (a) => put(a, 'memo.md', '外\n') }, async (app) => {
      await app.openMemo('中');
      await drop(app, '#main', [outer(app, 'memo.md')]);
      await app.waitFor(shows('memo', '外\n'));
      await app.select(0);
      await app.type('未保存 ');
      await app.waitFor((s) => s.doc.dirty);
      await app.close({ keep: true });
      writeFileSync(outer(app, 'memo.md'), 'ほかで直した\n');
      await app.start();
      await app.waitFor(shows('memo', '未保存 外\n'));
      await app.key('Ctrl+S');
      await app.waitFor((s) => !!s.ask, { message: '上書きするかを聞く' });
      assert.equal(read(app, 'memo.md'), X('ほかで直した\n', ''));
    }));

  it('（jade-rs）元のファイルが消えていたら、未保存の本文を新しいメモとして戻す', () =>
    withApp({ files: { '中.md': '中\n' }, beforeStart: (a) => put(a, 'memo.md', '外\n') }, async (app) => {
      await app.openMemo('中');
      await drop(app, '#main', [outer(app, 'memo.md')]);
      await app.waitFor(shows('memo', '外\n'));
      await app.select(0);
      await app.type('未保存 ');
      await app.waitFor((s) => s.doc.dirty);
      await app.close({ keep: true });
      unlinkSync(outer(app, 'memo.md'));
      await app.start();
      // 新しいメモにした下書きは、フォルダの中のメモと同じく、タブだけを戻す（前には出さない）
      const s = await app.waitFor((s) => s.drafts.orphans.length === 1, { message: '新しいメモとして戻る' });
      await app.click(`#tab-l-${s.drafts.tabs.findIndex((t) => t.new)}`);
      await app.waitFor(shows('memo', X('未保存 外\n', '')), { message: '本文が残る' });
      await app.key('Ctrl+S');
      await waitUntil(() => app.exists('memo.md'), { message: '開いているフォルダに保存できる' });
      assert.ok(!existsSync(outer(app, 'memo.md')), '外には作らない');
    }));

  it('（jade-rs）フォルダを 1 つも開いていなくても、開いて、書いて、起動し直して戻る', () =>
    withApp({ roots: false, beforeStart: noRoots }, async (app) => {
      await drop(app, '#main', [outer(app, 'memo.md')]);
      await app.waitFor(shows('memo', '外\n'), { message: 'ようこそ画面に落としても開く' });
      await app.select(0);
      await app.type('未保存 ');
      await app.waitFor((s) => s.doc.dirty);
      await app.restart();
      await app.waitFor(shows('memo', X('未保存 外\n', '')), { message: '未保存の本文が戻る' });
      await app.key('Ctrl+S');
      await waitUntil(() => read(app, 'memo.md') === '未保存 外\n');
      // ようこそ画面のまま（フォルダを開いたことにはしない）で、窓に戻ると外の書き換えを読む
      assert.equal((await app.state()).ready, false);
      await app.waitFor((s) => !s.doc.dirty);
      await new Promise((r) => setTimeout(r, 30));
      writeFileSync(outer(app, 'memo.md'), 'ほかで直した\n');
      await app.activate(false);
      await app.activate(true);
      await app.waitFor(shows('memo', 'ほかで直した\n'), { message: '外の書き換えを読む' });
    }));

  it('（jade-rs）自動保存でも元の場所に書き、外で書き換わっていれば書かない', () =>
    withApp(
      {
        files: { '中.md': '中\n' },
        prefs: { autoSave: true, autoSaveDelay: 0.5 },
        beforeStart: (a) => put(a, 'memo.md', '外\n'),
      },
      async (app) => {
        await app.openMemo('中');
        await drop(app, '#main', [outer(app, 'memo.md')]);
        await app.waitFor(shows('memo', '外\n'));
        await app.select(0);
        await app.type('自動 ');
        await waitUntil(() => read(app, 'memo.md') === X('自動 外\n', ''), { message: '自動保存で元の場所に書く' });
        await app.waitFor((s) => !s.doc.dirty);
        await new Promise((r) => setTimeout(r, 30));
        writeFileSync(outer(app, 'memo.md'), 'ほかで直した\n');
        await app.type('手元 ');
        await app.waitFor((s) => (s.notice ?? '').includes('他のアプリで更新されている'), { message: '書かずに知らせる' });
        assert.equal(read(app, 'memo.md'), 'ほかで直した\n');
      },
    ));

  it('（jade-rs）開いている間に外で消えたら、未保存の本文はタブに残り、未保存でなければタブを閉じる', () =>
    withApp(
      {
        files: { '中.md': '中\n' },
        beforeStart: (a) => {
          put(a, 'a.md', 'A\n');
          put(a, 'b.md', 'B\n');
        },
      },
      async (app) => {
        await app.openMemo('中');
        await drop(app, '#main', [outer(app, 'a.md'), outer(app, 'b.md')]);
        await app.waitFor(shows('b', 'B\n'), { message: '2 つとも開き、後の物が前に出る' });
        await app.select(0);
        await app.type('未保存 ');
        await app.waitFor((s) => s.doc.dirty);
        unlinkSync(outer(app, 'a.md'));
        unlinkSync(outer(app, 'b.md'));
        await app.activate(false);
        await app.activate(true);
        const s = await app.waitFor((s) => !s.tabs.some((t) => t.file.endsWith('/a.md')), { message: '未保存でないタブは閉じる' });
        assert.equal(s.doc.text, X('未保存 B\n', ''));
        assert.match(s.notice ?? '', /編集中の内容は、このタブに残しています/);
      },
    ));

  it('（jade-rs）後からそのフォルダを開くと、いつものメモになり、未保存の本文も残る', () =>
    withApp({ files: { '中.md': '中\n' }, beforeStart: (a) => put(a, 'memo.md', '外\n') }, async (app) => {
      await app.openMemo('中');
      await drop(app, '#main', [outer(app, 'memo.md')]);
      await app.waitFor(shows('memo', '外\n'));
      await app.select(0);
      await app.type('未保存 ');
      await app.waitFor((s) => s.doc.dirty);
      await app.close({ keep: true });
      app.editUiState((ui) => {
        ui.roots.push({ name: 'outer', dir: join(app.dir, 'outer') });
      });
      await app.start();
      const s = await app.waitFor(shows('memo', '未保存 外\n'), { message: '未保存の本文が戻る' });
      assert.equal(s.doc.file, X('outer/memo.md', ''));
      assert.equal(s.tabs.filter((t) => t.file.endsWith('memo.md')).length, 1);
      await app.key('Ctrl+S');
      await waitUntil(() => read(app, 'memo.md') === '未保存 外\n');
    }));

  // 外でファイル名の大文字・小文字だけが変わった後に、もう一度落として、両方に未保存の字がある（同じファイルを指すタブが 2 つ）
  const twoNames = (fn) =>
    withApp({ files: { '中.md': '中\n' }, beforeStart: (a) => put(a, 'memo.md', '外\n') }, async (app) => {
      await app.openMemo('中');
      for (const [title, typed] of [
        ['memo', '一つ目 '],
        ['Memo', '二つ目 '],
      ]) {
        if (title === 'Memo') renameSync(outer(app, 'memo.md'), outer(app, 'Memo.md'));
        await drop(app, '#main', [outer(app, `${title}.md`)]);
        await app.waitFor(shows(title, '外\n'));
        await app.select(0);
        await app.type(typed);
        await app.waitFor((s) => s.doc.dirty && s.doc.text === `${typed}外\n`);
      }
      await fn(app);
    });
  const BOTH = ['一つ目 外\n', '二つ目 外\n'];
  // 今ある下書きと、閉じたときに書いた下書きと、起動し直して戻った下書きに、両方の本文がある
  const keepsBoth = async (app) => {
    const has = (list) => BOTH.every((b) => list.some((d) => d.body === b));
    await app.waitFor((s) => has(s.drafts.tabs), { message: '両方の未保存の本文が残る' });
    await app.close({ keep: true });
    const saved = JSON.parse(readFileSync(join(app.appData, 'jade-gpui', 'ui-state.json'), 'utf8')).drafts;
    assert.ok(has(saved), `閉じたら消えた: ${JSON.stringify(saved.map((d) => d.body))}`);
    await app.start();
    await app.waitFor((s) => has(s.drafts.tabs), { message: '起動し直しても両方戻る' });
    assert.equal(read(app, 'Memo.md'), '外\n');
  };

  it('（jade-rs）大文字・小文字だけ違う名前で 2 つ開いて、そのフォルダを開いても、どちらの未保存の本文も残る', () =>
    twoNames(async (app) => {
      await app.pick([join(app.dir, 'outer')]);
      await app.command('フォルダを開く（サイドバーに追加）');
      await app.waitFor((s) => s.memos.some((m) => m.file === 'outer/Memo.md') && !s.watch.reloading, { message: '一覧に出る' });
      await keepsBoth(app);
    }));

  it('（jade-rs）大文字・小文字だけ違う名前で 2 つ開いて閉じ、そのフォルダを足して起動しても、どちらの未保存の本文も残る', () =>
    twoNames(async (app) => {
      await app.close({ keep: true });
      app.editUiState((ui) => {
        ui.roots.push({ name: 'outer', dir: join(app.dir, 'outer') });
      });
      await app.start();
      await app.waitFor((s) => s.memos.some((m) => m.file === 'outer/Memo.md'));
      await keepsBoth(app);
    }));

  it('（jade-rs）.md でないファイルは今までどおりリンクにし、サイドバーに落とした .md は取り込む', () =>
    withApp(
      {
        files: { '中.md': '中\n' },
        beforeStart: (a) => {
          put(a, 'memo.md', '外\n');
          put(a, '表.csv', '1,2\n');
        },
      },
      async (app) => {
        await app.openMemo('中');
        await drop(app, '#main', [outer(app, '表.csv')]);
        await app.waitFor((s) => s.doc.text.includes('[表.csv](<file:///'), { message: 'リンクが入る' });
        assert.equal((await app.state()).tabs.length, 1);
        await drop(app, 'row:memo:vault/中.md', [outer(app, 'memo.md')]);
        await app.waitFor((s) => s.modal === 'import', { message: '取り込みの画面が出る' });
      },
    ));

  it('（jade-rs）UTF-8 として読めない .md は、開かずに理由を知らせる', () =>
    withApp({ files: { '中.md': '中\n' } }, async (app) => {
      put(app, 'sjis.md', Buffer.from([0x93, 0xfa, 0x96, 0x7b]));
      await app.openMemo('中');
      await drop(app, '#main', [outer(app, 'sjis.md')]);
      await app.waitFor((s) => (s.notice ?? '').includes(X('「sjis.md」を開けませんでした', '無い')), { message: '理由を知らせる' });
      assert.equal((await app.state()).tabs.length, 1);
      assert.deepEqual(readFileSync(outer(app, 'sjis.md')), Buffer.from([0x93, 0xfa, 0x96, 0x7b]));
    }));
});

// 起動の途中（前回の一覧の控えが出てから、フォルダを読み直し終えるまで。JADE_TEST_SLOW_LOAD_MS で延ばす）に打った字と、
//   つながらない場所の外のメモ（2026-12-27 のレビューで見つかった、本文を失う道筋）
describe('フォルダの外の Markdown と起動の途中', () => {
  // 外のメモのタブ（と、prepare でした物）を残して終わり、読み直しを遅らせて起動する
  async function slowStart(app, between = () => {}, ms = '3000') {
    await app.close({ keep: true });
    await between();
    app.env.JADE_TEST_SLOW_LOAD_MS = ms;
    try {
      await app.start();
    } finally {
      delete app.env.JADE_TEST_SLOW_LOAD_MS;
    }
  }
  const files = { '中.md': '中\n', '別.md': '別\n' };
  const withLoose = (fn) =>
    withApp({ files, beforeStart: (a) => put(a, 'memo.md', '外\n') }, async (app) => {
      await app.openMemo('中');
      await drop(app, '#main', [outer(app, 'memo.md')]);
      await app.waitFor(shows('memo', '外\n'));
      await fn(app);
    });
  const uiOf = (app) => JSON.parse(readFileSync(join(app.appData, 'jade-gpui', 'ui-state.json'), 'utf8'));
  const savedDrafts = (app) => uiOf(app).drafts.map((d) => d.body);

  it('（jade-rs）外のメモのタブがあっても、起動の途中にフォルダの中のメモと新しいメモに打った字は、閉じても残る', () =>
    withLoose(async (app) => {
      await slowStart(app);
      await app.openMemo('別');
      await app.select(0);
      await app.type('途中 ');
      await app.waitFor((s) => s.doc.text === '途中 別\n');
      await app.key('Ctrl+N');
      await app.waitFor((s) => s.doc.text === '');
      await app.type('新しい');
      await app.waitFor((s) => s.doc.text === '新しい');
      await app.close({ keep: true });
      assert.deepEqual(savedDrafts(app).sort(), ['新しい', '途中 別\n'].sort());
      assert.ok(uiOf(app).tabs.some((f) => f.endsWith('/outer/memo.md')), '外のメモのタブも覚えたまま');
      await app.start();
      await app.waitFor((s) => ['新しい', '途中 別\n'].every((b) => s.drafts.tabs.some((t) => t.body === b)) && s.tabs.some((t) => t.file.endsWith('/outer/memo.md')), {
        message: '打った字とタブが戻る',
      });
    }));

  it('（jade-rs）起動の途中に打った字を、前回の下書きが置き換えない（中のメモも外のメモも）', () =>
    withLoose(async (app) => {
      await app.select(0);
      await app.type('前回外 ');
      await app.openMemo('別');
      await app.select(0);
      await app.type('前回別 ');
      await app.waitFor((s) => s.doc.dirty);
      // 控えに無いメモのタブがあると、タブと下書きは、フォルダを読み直し終えてから戻す（R107）
      await slowStart(app, () => {
        writeFileSync(app.path('後.md'), '後\n');
        app.editUiState((ui) => {
          ui.tabs.push('vault/後.md');
        });
      });
      await app.openMemo('別');
      await app.select(0);
      await app.type('今回別 ');
      await drop(app, '#main', [outer(app, 'memo.md')]);
      await app.waitFor((s) => s.doc?.title === 'memo');
      await app.select(0);
      await app.type('今回外 ');
      await app.waitFor((s) => s.memos.some((m) => m.title === '後'), { timeout: 8000 });
      const want = ['今回別 別\n', '前回別 別\n', '今回外 外\n', '前回外 外\n'].sort();
      const bodies = (s) => s.drafts.tabs.map((t) => t.body).filter((b) => b.includes('回'));
      await app.waitFor((s) => bodies(s).length >= 4, { message: '4 つとも残る' });
      assert.deepEqual(bodies(await app.state()).sort(), want);
      await app.close({ keep: true });
      assert.deepEqual(savedDrafts(app).sort(), want);
      assert.equal(app.file('別.md'), '別\n');
      assert.equal(read(app, 'memo.md'), '外\n');
    }));

  it('（jade-rs）つながらない場所の外のメモがあっても、ほかのタブと下書きと新しいメモは待たずに出て、そのタブも忘れない', () =>
    withLoose(async (app) => {
      await app.openMemo('別');
      await app.select(0);
      await app.type('未保存 ');
      await app.waitFor((s) => s.doc.dirty);
      const away = '//192.0.2.1/share/away.md'; // つながらないことが決まっている番地（RFC 5737）
      await app.close({ keep: true });
      writeFileSync(app.path('後.md'), '後\n');
      app.editUiState((ui) => {
        ui.tabs.push(away);
      });
      await app.start();
      // 起動した後から計る（start は、ほかのケースと並ぶと、起動の順番待ちが入る）。つながらない場所の待ちは 21 秒ほど
      const from = Date.now();
      await app.waitFor((s) => s.memos.some((m) => m.title === '後') && s.drafts.tabs.some((t) => t.body === '未保存 別\n') && s.tabs.some((t) => t.file.endsWith('/outer/memo.md')), {
        timeout: 30_000,
        message: 'ほかの物が出る',
      });
      assert.ok(Date.now() - from < 8000, `${Date.now() - from} ms 待った`);
      await app.close({ keep: true });
      assert.ok(uiOf(app).tabs.includes(away), 'つながらない場所のタブを忘れた');
    }));

  it('（jade-rs）分割の右のペイン・並び・ピン留め・前に出していた外のメモが、起動し直しても同じに戻る', () =>
    withApp(
      {
        files,
        beforeStart: (a) => {
          put(a, 'memo.md', '外\n');
          put(a, 'pin.md', 'ピン\n');
        },
      },
      async (app) => {
        await app.openMemo('中');
        await drop(app, '#main', [outer(app, 'pin.md')]);
        await app.waitFor(shows('pin', 'ピン\n'));
        await drop(app, '#main', [outer(app, 'memo.md')]);
        await app.waitFor(shows('memo', '外\n'));
        await app.key('Ctrl+\\');
        await app.waitFor((s) => s.other_tabs?.length === 2 && s.tabs.length === 1, { message: '右に分ける' });
        await app.close({ keep: true });
        app.editUiState((ui) => {
          ui.pinned = [ui.tabs.find((f) => f.endsWith('/pin.md'))];
          ui.tabs.sort((a, b) => b.endsWith('/pin.md') - a.endsWith('/pin.md'));
        });
        const before = uiOf(app);
        await app.start();
        const s = await app.waitFor((s) => s.other_tabs?.length === 2 && s.tabs.length === 1 && s.doc?.text === '外\n', { message: '左右とも戻る' });
        assert.equal(s.active_left, false, '右のペインが操作中のまま');
        await app.close({ keep: true });
        const after = uiOf(app);
        assert.deepEqual([after.tabs, after.rightTabs, after.pinned], [before.tabs, before.rightTabs, before.pinned]);
      },
    ));

  it('（jade-rs）元のファイルが見つからずに新しいメモにした下書きは、ファイルが戻れば、同じ起動の間に元のメモへ戻る', () =>
    withLoose(async (app) => {
      await app.select(0);
      await app.type('未保存 ');
      await app.waitFor((s) => s.doc.dirty);
      await app.close({ keep: true });
      unlinkSync(outer(app, 'memo.md'));
      await app.start();
      await app.waitFor((s) => s.drafts.orphans.length === 1, { message: '新しいメモとして戻る' });
      put(app, 'memo.md', '外\n');
      await app.activate(false);
      await app.activate(true);
      const s = await app.waitFor((s) => s.drafts.orphans.length === 0 && s.drafts.tabs.some((t) => t.file.endsWith('/outer/memo.md')), { message: '元のメモに戻る' });
      assert.equal(s.drafts.tabs.find((t) => t.file.endsWith('/outer/memo.md')).body, '未保存 外\n');
      assert.equal(read(app, 'memo.md'), '外\n');
    }));

  it('（jade-rs）共有モードでは、外のメモの場所（ユーザー名の入ったパス）を出さない', () =>
    withLoose(async (app) => {
      const texts = async () => (await app.painted('#path-row')).glyphs.sort((a, b) => a.bounds[0] - b.bounds[0]).map((g) => g.font?.text ?? '').join('');
      assert.match(await texts(), /フォルダの外: *C:/);
      await app.key('F5');
      const s = await app.waitFor((s) => (s.notice ?? '').includes('共有モードを始めました'), { message: '共有モードになる' });
      assert.ok(!/Temp|:[\\/]/.test(s.notice), s.notice);
      const shown = await texts();
      assert.match(shown, /フォルダの外: *outer/);
      assert.ok(!shown.includes('C:'), '場所が見えている');
    }));

  // 外のメモを読むのを ms だけ遅らせて起動する
  async function slowLoose(app, ms) {
    app.env.JADE_E2E_SLOW_LOOSE_MS = String(ms);
    try {
      await app.start();
    } finally {
      delete app.env.JADE_E2E_SLOW_LOOSE_MS;
    }
  }
  // 外のメモのある場所につながらなくする・つなげる（つながらない間は、そのファイルがある）
  const offFlag = (app) => join(app.dir, 'loose-off');
  const cutOff = (app) => {
    writeFileSync(offFlag(app), '');
    app.env.JADE_E2E_LOOSE_OFF = offFlag(app);
  };
  const reconnect = async (app) => {
    unlinkSync(offFlag(app));
    await app.activate(false);
    await app.activate(true);
  };
  const isMemo = (t) => (t.file ?? t).endsWith('/outer/memo.md'); // もう一方のペインのタブは、ファイルの名前だけ

  it('（jade-rs）右のペインが外のメモだけのとき、左で打っている途中に読めても、続きの字は左に入る', () =>
    withLoose(async (app) => {
      await app.key('Ctrl+\\');
      await app.waitFor((s) => s.active_left === false && s.tabs.some(isMemo), { message: '右に分ける' });
      await app.close({ keep: true });
      assert.equal(uiOf(app).activeRight, true, '右を操作中のまま終えた');
      await slowLoose(app, 2500);
      await app.waitFor((s) => s.doc?.title === '中' && s.other_tabs == null, { message: '左だけ先に出る' });
      await app.select(0);
      await app.keyText('1');
      await app.waitFor((s) => s.doc.text === '1中\n');
      await app.waitFor((s) => [...s.tabs, ...(s.other_tabs ?? [])].some(isMemo), { timeout: 10_000, message: '右のペインが戻る' });
      await app.keyText('2');
      const s = await app.waitFor((s) => s.drafts.tabs.some((t) => t.body.includes('2')), { message: '続きの字が入る' });
      assert.equal(s.drafts.tabs.find((t) => t.body.includes('2')).body, '12中\n');
      assert.equal(s.doc.title, '中');
      assert.ok(s.other_tabs.some(isMemo), '外のメモは右のペインに戻る');
    }));

  it('（jade-rs）右のペインが外のメモだけのとき、最後に見ていた物を出し、操作していなければ右を操作中に戻す', () =>
    withApp({ files, beforeStart: (a) => ['a', 'b', 'c'].forEach((n) => put(a, `${n}.md`, `${n}\n`)) }, async (app) => {
      await app.openMemo('中');
      await drop(app, '#main', [outer(app, 'a.md')]);
      await app.waitFor(shows('a', 'a\n'));
      await app.key('Ctrl+\\');
      await app.waitFor((s) => s.active_left === false);
      await drop(app, '#main', [outer(app, 'b.md'), outer(app, 'c.md')]);
      await app.waitFor(shows('c', 'c\n'));
      await app.close({ keep: true });
      app.editUiState((ui) => {
        ui.tabs = ui.tabs.filter((f) => f === 'vault/中.md');
        ui.rightTabs = ['a', 'b', 'c'].map((n) => outer(app, `${n}.md`).replaceAll('\\', '/'));
        ui.activeRight = true;
        ui.recent = [ui.rightTabs[1], ...ui.recent.filter((f) => f !== ui.rightTabs[1])];
      });
      await slowLoose(app, 1000);
      const s = await app.waitFor((s) => s.active_left === false && s.tabs.length === 3 && s.doc?.title === 'b', { message: '最後に見ていた b が右に出る' });
      assert.deepEqual(s.tabs.map((t) => t.file.at(-4)), ['a', 'b', 'c']);
    }));

  it('（jade-rs）待っている外のメモを落として開いて閉じたら、読み終わってもタブは戻ってこない', () =>
    withLoose(async (app) => {
      await app.close({ keep: true });
      await slowLoose(app, 3000);
      await drop(app, '#main', [outer(app, 'memo.md')]);
      await app.waitFor(shows('memo', '外\n'), { message: '落とせば待たずに開く' });
      await app.key('Ctrl+W');
      await app.waitFor((s) => !s.tabs.some(isMemo), { message: '閉じる' });
      await new Promise((r) => setTimeout(r, 3500)); // 遅らせた読みが終わるまで
      assert.ok(!(await app.state()).tabs.some(isMemo), '閉じたタブが戻った');
    }));

  it('（jade-rs）前回最後に見ていた外のメモにつながらないときは、代わりのタブを出し、つながれば外のメモに替わる', () =>
    withLoose(async (app) => {
      await app.close({ keep: true });
      cutOff(app);
      await app.start();
      await app.waitFor(shows('中', '中\n'), { message: '代わりのタブが出る' });
      await reconnect(app);
      await app.waitFor(shows('memo', '外\n'), { message: 'つながれば外のメモが前に出る' });
    }));

  it('（jade-rs）フォルダを 1 つも開いていないとき、つながらない外のメモの下書きは、つながれば同じ起動の間に戻る', () =>
    withApp({ roots: [], beforeStart: noRoots }, async (app) => {
      await drop(app, '#main', [outer(app, 'memo.md')]);
      await app.waitFor(shows('memo', '外\n'));
      await app.select(0);
      await app.type('未保存 ');
      await app.waitFor((s) => s.doc.dirty);
      await app.close({ keep: true });
      cutOff(app);
      for (let i = 0; i < 2; i++) {
        await app.start();
        await app.waitFor((s) => (s.notice ?? '').includes('つながりません'), { message: 'つながらないことを知らせる' });
        await app.close({ keep: true });
        assert.deepEqual(savedDrafts(app), ['未保存 外\n'], '下書きは残り、増えない');
      }
      await app.start();
      await app.waitFor((s) => (s.notice ?? '').includes('つながりません'));
      await reconnect(app);
      await app.waitFor(shows('memo', '未保存 外\n'), { message: 'つながれば下書きが戻る' });
      assert.equal(read(app, 'memo.md'), '外\n');
    }));

  it('（jade-rs）つながらない外のメモの下書きは、何度起動し直しても 1 件のまま残り、つながれば元のメモへ戻る', () =>
    withLoose(async (app) => {
      await app.select(0);
      await app.type('未保存 ');
      await app.waitFor((s) => s.doc.dirty);
      await app.close({ keep: true });
      cutOff(app);
      for (let i = 0; i < 3; i++) {
        await app.start();
        await app.waitFor((s) => s.drafts.orphans.length === 1, { message: '新しいメモとして戻る' });
        await app.close({ keep: true });
        assert.deepEqual(savedDrafts(app), ['未保存 外\n'], '下書きは残り、増えない');
      }
      await app.start();
      await app.waitFor((s) => s.drafts.orphans.length === 1);
      await reconnect(app);
      const s = await app.waitFor((s) => s.drafts.orphans.length === 0 && s.tabs.some(isMemo), { message: '元のメモへ戻る' });
      assert.deepEqual(s.drafts.tabs.filter((t) => t.body.includes('未保存')).map((t) => t.body), ['未保存 外\n']);
      assert.equal(read(app, 'memo.md'), '外\n');
    }));

  it('（jade-rs）共有モードでは、下書きの知らせにも外のメモの場所を出さない（始める前に出ていた知らせも）', () =>
    withLoose(async (app) => {
      await app.select(0);
      await app.type('未保存 ');
      await app.waitFor((s) => s.doc.dirty);
      await app.close({ keep: true });
      unlinkSync(outer(app, 'memo.md'));
      await app.start();
      const notices = async () => {
        const s = await app.state();
        return JSON.stringify([s.notice, s.drafts.errors]); // 今出ている物だけ（s.notices は、これまでに出た物の全部）
      };
      await app.waitFor((s) => (s.notice ?? '').includes('元のファイルが見つからない'), { message: '下書きの知らせ' });
      assert.match(await notices(), /outer\/memo\.md/);
      await app.openMemo('中');
      await app.key('F5');
      await app.waitFor((s) => (s.notice ?? '').includes('共有モードを始めました'));
      const all = await notices();
      assert.match(all, /元のファイル: memo\.md/, 'どのメモかは分かる');
      assert.ok(!all.includes('outer/memo.md'), all);
    }));

  const saved = (app) => savedDrafts(app).filter((b) => /つ目/.test(b)).sort();
  const twoDrafts = ['一つ目 外\n', '二つ目 外\n'];
  // 同じ外のメモの下書きが 2 件ある状態で、つながらないまま起動する
  async function withTwoDrafts(app) {
    await app.select(0);
    await app.type('一つ目 ');
    await app.waitFor((s) => s.doc.dirty);
    await app.close({ keep: true });
    cutOff(app);
    await app.start();
    await app.waitFor((s) => s.drafts.orphans.length === 1, { message: '1 件目が新しいメモになる' });
    // 窓を切り替えずに落とすと開ける（読み直しはまだつながらないまま）
    await drop(app, '#main', [outer(app, 'memo.md')]);
    await app.waitFor(shows('memo', '外\n'));
    await app.select(0);
    await app.type('二つ目 ');
    await app.waitFor((s) => s.doc.text === '二つ目 外\n');
    await app.close({ keep: true });
    assert.deepEqual(saved(app), twoDrafts);
    await app.start();
    await app.waitFor((s) => s.drafts.orphans.length === 2, { message: '2 件とも新しいメモになる' });
  }

  it('（jade-rs）同じ外のメモの下書きが 2 件あるとき、元のファイルが戻っても、どちらも消えない', () =>
    withLoose(async (app) => {
      await withTwoDrafts(app);
      await reconnect(app);
      await app.waitFor((s) => s.tabs.some(isMemo), { message: '1 件は元のメモへ戻る' });
      const s = await app.state();
      assert.deepEqual(s.drafts.tabs.map((t) => t.body).filter((b) => /つ目/.test(b)).sort(), twoDrafts);
      await app.close({ keep: true });
      assert.deepEqual(saved(app), twoDrafts, '下書きは 2 件とも残る');
      await app.start();
      await app.waitFor((s) => twoDrafts.every((b) => s.drafts.tabs.some((t) => t.body === b)), { message: '起動し直しても 2 件とも戻る' });
      assert.equal(read(app, 'memo.md'), '外\n');
    }));

  it('（jade-rs）代わりのタブに、キーを伴わずに字が入ったとき（音声入力など）も、続きの字は同じタブに入る', () =>
    withLoose(async (app) => {
      await app.close({ keep: true });
      cutOff(app);
      await app.start();
      await app.waitFor(shows('中', '中\n'), { message: '代わりのタブが出る' });
      await app.type('1');
      await app.waitFor((s) => s.doc.text === '1中\n');
      await reconnect(app);
      await app.waitFor((s) => s.tabs.some(isMemo), { message: '外のメモのタブが戻る' });
      await app.type('2');
      const s = await app.waitFor((s) => s.drafts.tabs.some((t) => t.body.includes('2')));
      assert.equal(s.drafts.tabs.find((t) => t.body.includes('2')).body, '12中\n');
    }));

  it('（jade-rs）左に別の .md を落とした後に右の外のメモが読めても、操作は左に残る', () =>
    withLoose(async (app) => {
      put(app, 'b.md', 'b\n');
      await app.key('Ctrl+\\');
      await app.waitFor((s) => s.active_left === false && s.tabs.some(isMemo));
      await app.close({ keep: true });
      await slowLoose(app, 2500);
      await drop(app, '#main', [outer(app, 'b.md')]);
      await app.waitFor(shows('b', 'b\n'));
      const s = await app.waitFor((s) => [...s.tabs, ...(s.other_tabs ?? [])].some(isMemo), { timeout: 10_000, message: '右のペインが戻る' });
      assert.equal(s.active_left, true);
      assert.equal(s.doc.title, 'b');
    }));

  it('（jade-rs）前回のタブを戻す前に落として開いた外のメモのタブを、すぐ終えても忘れない', () =>
    withLoose(async (app) => {
      await slowStart(app, () => {
        writeFileSync(app.path('後.md'), '後\n');
        app.editUiState((ui) => {
          ui.tabs.push('vault/後.md');
        });
      }, '6000');
      await drop(app, '#main', [outer(app, 'memo.md')]);
      await app.waitFor(shows('memo', '外\n'));
      await app.close({ keep: true });
      assert.ok(uiOf(app).tabs.some((f) => f.endsWith('/outer/memo.md')), JSON.stringify(uiOf(app).tabs));
    }));

  it('（jade-rs）つながらない間に足したフォルダにそのファイルがあれば、つながったときに、下書きはフォルダの中のメモへ戻る', () =>
    withLoose(async (app) => {
      await app.select(0);
      await app.type('未保存 ');
      await app.waitFor((s) => s.doc.dirty);
      await app.close({ keep: true });
      cutOff(app);
      app.editUiState((ui) => {
        ui.roots.push({ name: 'outer', dir: join(app.dir, 'outer') });
      });
      await app.start();
      await app.waitFor((s) => s.drafts.orphans.length === 1, { message: '新しいメモとして戻る' });
      await reconnect(app);
      const s = await app.waitFor((s) => s.drafts.orphans.length === 0 && s.tabs.some((t) => t.file === 'outer/memo.md'), { message: 'フォルダの中のメモへ戻る' });
      assert.deepEqual(s.drafts.tabs.map((t) => t.body).filter((b) => b.includes('未保存')), ['未保存 外\n']);
      assert.equal(s.tabs.filter((t) => t.file.endsWith('memo.md')).length, 1);
    }));

  it('（jade-rs）元のファイルが UTF-8 で読めない形で戻っても、新しいメモにした下書きは消えない', () =>
    withApp({ files }, async (app) => {
      await app.openMemo('別');
      await app.select(0);
      await app.type('未保存 ');
      await app.waitFor((s) => s.doc.dirty);
      await app.close({ keep: true });
      unlinkSync(app.path('別.md'));
      await app.start();
      await app.waitFor((s) => s.drafts.orphans.length === 1, { message: '新しいメモとして戻る' });
      writeFileSync(app.path('別.md'), Buffer.from([0x95, 0xca, 0x0a])); // Shift-JIS の「別」
      await app.activate(false);
      await app.activate(true);
      await app.waitFor((s) => s.memos.some((m) => m.title === '別'), { message: '一覧に戻る' });
      const s = await app.state();
      assert.ok(s.drafts.tabs.some((t) => t.body === '未保存 別\n'), JSON.stringify(s.drafts.tabs));
      await app.close({ keep: true });
      assert.deepEqual(savedDrafts(app), ['未保存 別\n']);
    }));

  it('（jade-rs）名前の大文字・小文字だけが変わったメモを開いて打っていても、前回の下書きが置き換えない', () =>
    withLoose(async (app) => {
      await app.select(0);
      await app.type('前回 ');
      await app.waitFor((s) => s.doc.dirty);
      await app.close({ keep: true });
      renameSync(outer(app, 'memo.md'), outer(app, 'Memo.md'));
      cutOff(app);
      app.editUiState((ui) => {
        ui.roots.push({ name: 'outer', dir: join(app.dir, 'outer') });
      });
      await app.start();
      await app.waitFor((s) => s.drafts.orphans.length === 1, { message: '新しいメモとして戻る' });
      await app.openMemo('Memo');
      await app.select(0);
      await app.type('今回 ');
      await app.waitFor((s) => s.doc.text === '今回 外\n');
      await reconnect(app);
      await new Promise((r) => setTimeout(r, 1500)); // 読み直しが済むまで（何も起きないことを見る）
      const want = ['今回 外\n', '前回 外\n'];
      const s = await app.state();
      assert.deepEqual(s.drafts.tabs.map((t) => t.body).filter((b) => b.includes('回')).sort(), want);
      await app.close({ keep: true });
      assert.deepEqual(savedDrafts(app).sort(), want);
    }));
});
