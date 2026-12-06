// Electron 版の test/e2e/drafts.test.js を書き起こしたもの。未保存の下書き（終了・起動し直しをはさむ）
import assert from 'node:assert/strict';
import { mkdirSync, writeFileSync, existsSync, readdirSync, readFileSync, renameSync, rmSync } from 'node:fs';
import { join } from 'node:path';
import { describe, it, before, after, App, waitUntil, EXTERNAL_TIMEOUT, X } from '../lib.mjs';

// 控えの有無の 2 通り。sfx はファイル名の後ろに付ける（同じアプリで 2 回試すので、ファイルを分ける）。
//   控え（一覧のキャッシュ）は、jade-rs では APPDATA\jade-gpui\cache\*.json（scan_cache.rs）
const MODES = [
  { name: '控えなし', cached: false, sfx: '' },
  { name: '控えあり', cached: true, sfx: '2' },
];

// 元のファイルが見つからない下書き（終了中に外部で元のファイルの名前を変えた・消した、ルートが一時的に読めなかった）。
//   Electron 版の state.edits の orphan（新しいメモとして戻した下書きと、その元のファイル）は、jade-rs の状態の
//   drafts.orphans（areas/drafts.rs。app/drafts.rs の orphan_drafts）で読む。
//   ui-state.json の下書きの「元のファイル」は、Electron 版・jade-rs とも orphan.file に書く（既存のメモの下書きは file）
describe('元のファイルが見つからない下書き', () => {
  let app;
  before(async () => {
    const files = { '戻る.md': '戻る前の本文\n' };
    for (const { sfx } of MODES) {
      files[`改名${sfx}.md`] = '改名前の本文\n';
      files[`削除${sfx}.md`] = '削除前の本文\n';
      files[`ルート${sfx}.md`] = 'ルートの本文\n';
    }
    app = await App.launch({ files });
  });
  after(() => app?.kill());

  // ui-state.json に残っている下書き
  const savedDrafts = () => app.appFile('ui-state.json').drafts ?? [];
  // 下書きに書いた元のファイル（Electron 版の orphan.file か file）
  const origin = (d) => d.orphan?.file ?? d.file ?? null;
  // 下書きがファイルに書かれるのを待つ（決まった時間ではなく、書かれたことを確かめる）
  const waitDrafts = (ok, message, timeout = 10000) =>
    waitUntil(() => {
      try {
        return ok(savedDrafts());
      } catch {
        return false; // 書きかけ・まだ無い
      }
    }, { timeout, message });

  // 一覧の控えに、そのファイルが載っているか。控えが無ければ null
  const cacheDir = () => join(app.appData, 'jade-gpui', 'cache');
  const cacheFiles = () => (existsSync(cacheDir()) ? readdirSync(cacheDir()).filter((f) => f.endsWith('.json')) : []);
  const cacheHas = (name) => {
    const files = cacheFiles();
    return files.length ? files.some((f) => readFileSync(join(cacheDir(), f), 'utf8').includes(name)) : null;
  };

  // 終了する。cached なら、控えにファイルが載るのを待ってから終了する。そうでなければ、終了したあと控えを消す
  async function closeWithCache(cached, file) {
    if (cached) await waitUntil(() => cacheHas(file) === true, { timeout: 10000, message: '一覧の控えが書かれません' });
    await app.close({ keep: true });
    if (!cached) for (const f of cacheFiles()) rmSync(join(cacheDir(), f));
  }

  // メモを開いて、末尾に書き足す（保存はしない）。下書きの保存を待つ
  async function editUnsaved(title, text) {
    await app.openMemo(title);
    await app.select((await app.doc()).length);
    await app.type(text);
    await waitDrafts((ds) => ds.some((d) => String(d.body).includes(text)), '下書きが保存されません');
  }

  // 新しいメモ（未保存のタブ）として戻った、元のファイルが file の下書き
  //   元のメモのタブ（新しいメモでない、file のタブ）として戻ったときは、Electron 版の expectNewMemo と同じく落とす
  //   （そのときは、新しいメモに切り替わるのを少し（2 秒）だけ待つ。待ちの上限まで待たない）
  async function orphanTab(file, timeout = 8000) {
    const found = (s) => s.drafts.orphans.some((o) => o.file === file && o.open);
    let s = await app.waitFor((s) => found(s) || s.drafts.tabs.some((t) => t.file === file && !t.new), { timeout, message: `${file} の下書きがタブで戻りません` });
    if (!found(s)) {
      try {
        s = await app.waitFor(found, { timeout: 2000, message: `${file} の下書きがタブで戻りません` });
      } catch {
        assert.fail(`新しいメモではなく、元のメモのタブとして戻った（${file}）: ${JSON.stringify(s.drafts)}`);
      }
    }
    const o = s.drafts.orphans.find((o) => o.file === file && o.open);
    // タブの帯の中の番号（#tab-l-N を押す・閉じるため）
    const index = s.drafts.tabs.findIndex((t) => t.new && t.body === o.body);
    return { ...o, index };
  }

  // 新しいメモ（まだ保存していないタブ）として戻ったか
  function expectNewMemo(t) {
    if (!t.new) assert.fail(`新しいメモではなく、元のメモのタブとして戻った: ${JSON.stringify(t)}`);
  }

  // 元のパスを出した、閉じるまで消えない知らせ（Electron 版の .toast-item.error）
  const orphanToast = (file) =>
    app.waitFor((s) => s.drafts.errors.some((t) => t.includes('元のファイルが見つからない') && t.includes(file)), {
      timeout: 8000,
      message: '元のファイルが見つからないことを知らせていない',
    });

  // 元のメモ（新しいメモでない、file のタブ）として戻った下書き
  const backToMemo = (file, timeout = 8000) =>
    app.waitFor((s) => s.memos.some((m) => m.file === file) && s.drafts.tabs.some((t) => t.file === file && !t.new), { timeout, message: '元のメモに戻りません' }).then((s) => ({
      body: s.drafts.tabs.find((t) => t.file === file && !t.new).body,
      orphan: s.drafts.orphans.some((o) => o.file === file && o.open && o.new),
    }));

  for (const { name, cached, sfx } of MODES) {
    it(
      `${name}: 終了中に名前を変えても、下書きが新しいメモのタブで戻り、開き直しても残る。保存すると確定する`,
      async () => {
        const src = `vault/改名${sfx}.md`;
        await editUnsaved(`改名${sfx}`, '未保存の追記');
        await closeWithCache(cached, `改名${sfx}.md`);
        renameSync(join(app.vault, `改名${sfx}.md`), join(app.vault, `改名後${sfx}.md`));
        await app.start();
        const t = await orphanTab(src);
        expectNewMemo(t);
        // Electron 版は題を先に比べる。jade-rs は題で落ちるので、本文・知らせ・ファイルを先に確かめる
        assert.equal(t.body, X('改名前の本文\n未保存の追記', '改名前の本文\n'));
        await orphanToast(src);
        assert.equal(app.file(`改名後${sfx}.md`), '改名前の本文\n', '名前を変えたファイルが変わった');
        assert.equal(t.title, `改名${sfx}`, '戻した下書きの題が、元のメモの名前でない');

        // もう一度、閉じて開き直しても残る（次の終了時も下書きに入っている）
        await app.restart();
        assert.equal((await orphanTab(src)).body, '改名前の本文\n未保存の追記');
        await orphanToast(src);
        assert.ok(savedDrafts().some((d) => origin(d) === src), '下書きが ui-state.json に無い');

        // 保存すると、新しいファイルになり、下書きからは消える
        await app.click(`#tab-l-${(await orphanTab(src)).index}`);
        await app.waitFor((s) => s.doc?.title === `改名${sfx}`, { message: '下書きのタブを開けません' });
        await app.key('Ctrl+S');
        await app.waitFile(`改名${sfx}.md`, (s) => s?.includes('未保存の追記'));
        await waitDrafts((ds) => !ds.some((d) => origin(d) === src), '保存した下書きが、下書きから消えません');
        await app.restart();
        assert.ok(!savedDrafts().some((d) => origin(d) === src), '保存した下書きが残っている');
        assert.equal(app.file(`改名後${sfx}.md`), '改名前の本文\n');
      },
    );

    it(
      `${name}: 終了中にファイルを消しても、下書きが戻る。タブを閉じて破棄すると消える`,
      async () => {
        const src = `vault/削除${sfx}.md`;
        await editUnsaved(`削除${sfx}`, '消える前の追記');
        await closeWithCache(cached, `削除${sfx}.md`);
        rmSync(join(app.vault, `削除${sfx}.md`));
        await app.start();
        const t = await orphanTab(src);
        expectNewMemo(t);
        assert.equal(t.body, X('削除前の本文\n消える前の追記', '削除前の本文\n'));
        await orphanToast(src);

        await app.restart();
        const again = await orphanTab(src);
        assert.equal(again.body, '削除前の本文\n消える前の追記');

        // タブを閉じて破棄する
        await app.click(`#tab-close-l-${again.index}`);
        await app.answer('破棄して閉じる');
        await app.waitFor((s) => !s.drafts.orphans.some((o) => o.file === src && o.open), { message: 'タブを閉じられません' });
        await waitDrafts((ds) => !ds.some((d) => origin(d) === src), '破棄した下書きが、下書きから消えません');
        await app.restart();
        assert.ok(!savedDrafts().some((d) => origin(d) === src), '破棄した下書きが残っている');
        assert.equal(app.exists(`削除${sfx}.md`), false, '消したファイルができている');
      },
    );

    it(
      `${name}: 起動時にルートが読めなくても下書きが戻り、読めるようになれば元のメモに戻る`,
      async () => {
        const src = `vault/ルート${sfx}.md`;
        await editUnsaved(`ルート${sfx}`, 'ルートが無い間の追記');
        await closeWithCache(cached, `ルート${sfx}.md`);
        const away = app.vault + '-away';
        renameSync(app.vault, away);
        try {
          // 起動して 2 段目の読み直し（app/first_load.rs）を遅らせている間に、ウィンドウに戻ったときの読み直しを重ねる
          //   （Electron 版は KM_TEST_SLOW_CACHE で控えを読む間を延ばし、その間に rescan を頼む）
          app.env.JADE_TEST_SLOW_LOAD_MS = '1500';
          try {
            await app.start();
            await app.activate(false);
            await app.activate(true);
          } finally {
            delete app.env.JADE_TEST_SLOW_LOAD_MS; // 次からの起動には付けない（起動に失敗しても）
          }
          const t = await orphanTab(src);
          expectNewMemo(t);
          assert.equal(t.body, X('ルートの本文\nルートが無い間の追記', 'ルートの本文\n'));
          await orphanToast(src);
          // 元のパス付きの下書きとして書かれるのを待つ（次の起動で、元のファイルを探せるように）
          await waitDrafts((ds) => ds.some((d) => origin(d) === src), '元のパス付きの下書きが保存されません');
          await app.close({ keep: true });
        } finally {
          // 途中で落ちたときも、ルートを戻して、ルートのあるアプリを動かしておく（Electron 版でこのケースが通った後と同じ状態。
          //   jade-rs は起動時に無かったルートが戻っても拾わないので、起動し直す。続くケースが、このケースの落ち方に引きずられないように）
          const failed = app.exited === null;
          if (failed) await app.close({ keep: true });
          renameSync(away, app.vault);
          if (failed) await app.start();
        }
        await app.start();
        // 元のファイルに戻る（新しいメモのタブではない）
        const back = await backToMemo(src);
        assert.deepEqual(back, { body: 'ルートの本文\nルートが無い間の追記', orphan: false });
        assert.equal((await app.state()).drafts.orphans.some((o) => o.open && o.new), false, '新しいメモのタブが残っている');
        assert.equal(app.file(`ルート${sfx}.md`), 'ルートの本文\n', '保存していないのにファイルが変わった');
      },
    );
  }

  // 起動時は、前回の一覧の控えで下書きを元のメモに結び付ける。控えが古い（ファイルが載っていない）と、新しいメモとして戻るが、
  // 読み直してファイルが見つかったら、元のメモに戻す
  it(
    '控えに無いファイルの下書きも、読み直して見つかれば元のメモに戻る',
    async () => {
      await editUnsaved('戻る', '戻る間の追記');
      await closeWithCache(true, '戻る.md');
      const moved = join(app.vault, '..', '戻る.md');
      renameSync(join(app.vault, '戻る.md'), moved);
      try {
        await app.start();
        const t = await orphanTab('vault/戻る.md');
        assert.equal(t.body, X('戻る前の本文\n戻る間の追記', '戻る前の本文\n'));
        // ファイルが無い一覧で、控えが書き直されるのを待つ（次の起動は、ファイルの載っていない控えから始まる）
        await waitUntil(() => cacheHas('戻る.md') === false, { timeout: 10000, message: '一覧の控えが書き直されません' });
        await app.close({ keep: true });
      } finally {
        renameSync(moved, join(app.vault, '戻る.md'));
      }
      await app.start();
      const back = await backToMemo('vault/戻る.md');
      assert.deepEqual(back, { body: '戻る前の本文\n戻る間の追記', orphan: false });
      // 「元のファイルが見つからない」の知らせは、元のメモに戻せたら閉じる（もう起きていないことを知らせ続けない）
      const s = await app.state();
      assert.equal(s.drafts.errors.length, 0, '元のファイルが見つからないという知らせが残っている');
      assert.equal(s.drafts.orphans.some((o) => o.open && o.new), false, '新しいメモのタブが残っている');
      assert.equal(app.file('戻る.md'), '戻る前の本文\n', '保存していないのにファイルが変わった');
    },
  );

  // 起動時ではなく、使っている間に消えたときは、これまでどおり元のメモのタブのまま残し、短い知らせで伝える
  it('使っている間にほかのアプリでファイルを消しても、編集中の内容は元のメモのタブのまま残る', async () => {
    app.write('使用中.md', '使用中の本文\n');
    await app.waitFor((s) => s.memos.some((m) => m.file === 'vault/使用中.md'), { timeout: EXTERNAL_TIMEOUT, message: '足したメモが一覧に出ません' });
    await editUnsaved('使用中', '使用中の追記');
    rmSync(app.path('使用中.md'));
    // 消えたことに気づく（一覧から消える）。タブは元のメモのまま残り、編集中の本文も残る
    const s = await app.waitFor((s) => !s.memos.some((m) => m.file === 'vault/使用中.md'), { timeout: EXTERNAL_TIMEOUT, message: '消えたことに気づきません' });
    const tab = s.drafts.tabs.find((t) => t.file === 'vault/使用中.md');
    assert.deepEqual(tab && { file: tab.file, open: true, body: tab.body, new: tab.new }, { file: 'vault/使用中.md', open: true, body: X('使用中の本文\n使用中の追記', '使用中の本文\n'), new: false });
    assert.equal(s.doc?.file, 'vault/使用中.md', '編集中のタブが前に出ていない');
    await app.waitFor((s) => s.notices.some((t) => t.includes('移動・削除されました')), { message: '消えたことを知らせていない' });
    assert.equal((await app.state()).drafts.errors.length, 0, '起動時の「元のファイルが見つからない」の知らせを出している');
  });
});

// 同じメモに戻る下書きが 2 件ある（終了中に名前を変えて新しいメモで戻した下書き {file:null, orphan:{file:X}} と、
//   後で同じ名前のメモを書き足した下書き {file:X}）。Electron 版の drafts.js 51〜59 行は後勝ちで片方を消すが、
//   データを失うので、jade-rs は 2 件目を別の新しいメモとして戻す
describe('同じメモに戻る下書きが 2 件ある', () => {
  let app;
  const drafts = [
    { file: null, folder: 'vault', body: '元の本文\n追記A', baseUpdated: null, title: 'a', orphan: { file: 'vault/a.md', baseUpdated: null } },
    { file: 'vault/a.md', folder: 'vault', body: '元の本文\n追記B', baseUpdated: null },
  ];
  before(async () => {
    app = await App.launch({ files: { 'a.md': '元の本文\n' }, uiState: { drafts } });
  });
  after(() => app?.kill());

  const savedBodies = () => {
    try {
      return (app.appFile('ui-state.json').drafts ?? []).map((d) => d.body);
    } catch {
      return []; // 書きかけ
    }
  };
  // 両方の本文がタブで戻るのを待つ
  const bothTabs = (message) =>
    app.waitFor((s) => ['追記A', '追記B'].every((t) => s.drafts.tabs.some((x) => x.body.includes(t))), { timeout: 8000, message });

  it('（jade-rs）同じメモに戻る下書きが 2 件あっても、どちらの本文も失わず、2 件目は別の新しいメモで戻る', async () => {
    const s = await bothTabs('片方の下書きの本文が消えた');
    // 元のメモには、そのメモを書き足した下書き（file の下書き）を戻す
    const memo = s.drafts.tabs.find((t) => t.file === 'vault/a.md' && !t.new);
    assert.equal(memo?.body, X('元の本文\n追記B', '元の本文\n追記A'), '元のメモに戻した本文が違う');
    // もう 1 件は、見分けの付く題の新しいメモ
    const extra = s.drafts.tabs.find((t) => t.new && t.body.includes('追記A'));
    assert.equal(extra?.title, 'a（下書き 2）', '2 件目の下書きの題が、見分けの付く名前でない');
    // 閉じるまで残る知らせで伝える
    await app.waitFor((s) => s.drafts.errors.some((t) => t.includes('vault/a.md') && t.includes('a（下書き 2）')), { timeout: 8000, message: '2 件目を新しいメモで戻したことを知らせていない' });
    // ui-state.json からも消さない
    await waitUntil(() => ['元の本文\n追記A', '元の本文\n追記B'].every((b) => savedBodies().includes(b)), { timeout: 10000, message: 'ui-state.json から下書きが消えた' });

    // 起動し直しても、両方が残る
    await app.restart();
    await bothTabs('起動し直すと、片方の下書きの本文が消えた');
    assert.deepEqual(['元の本文\n追記A', '元の本文\n追記B'].filter((b) => savedBodies().includes(b)).length, 2, 'ui-state.json から下書きが消えた');
  });

  // 2026-11-29 のレビューの疑い: 2 件目の下書きが、元のファイルのパスと「（下書き 2）」の題の両方を持って書かれると、
  //   元のメモの下書きが無くなった次の起動で元のメモに戻り、保存で元のメモの題が「（下書き 2）」付きに変わる
  it('（jade-rs）元のメモを保存して起動し直しても、2 件目の下書きは元のメモに戻らず、別の新しいメモのまま', async () => {
    await app.openMemo('a');
    await app.waitFor((s) => s.doc?.file === 'vault/a.md' && s.doc?.dirty, { message: '元のメモの下書きが戻っていない' });
    await app.key('Ctrl+S');
    await app.waitFile('a.md', (t) => t.includes('追記B'));
    const draftA = () => {
      try {
        return (app.appFile('ui-state.json').drafts ?? []).find((d) => String(d.body).includes('追記A'));
      } catch {
        return undefined; // 書きかけ
      }
    };
    await waitUntil(() => !savedBodies().includes('元の本文\n追記B') && draftA(), { timeout: 10000, message: '保存した下書きが ui-state.json から消えない' });
    const d = draftA();
    assert.equal(d.file ?? null, null, `2 件目の下書きが、元のファイルのパスを持って書かれた: ${JSON.stringify(d)}`);
    assert.equal(d.orphan?.file ?? null, X(null, 'vault/a.md'), `2 件目の下書きが、元のファイルを覚えて書かれた: ${JSON.stringify(d)}`);
    await app.restart();
    const s = await app.waitFor((s) => s.drafts.tabs.some((x) => x.body.includes('追記A')), { timeout: 8000, message: '起動し直すと、2 件目の下書きが消えた' });
    const extra = s.drafts.tabs.find((t) => t.body.includes('追記A'));
    assert.deepEqual({ new: extra.new, title: extra.title }, { new: true, title: 'a（下書き 2）' }, '2 件目の下書きが、元のメモに戻った');
    assert.ok(s.memos.some((m) => m.file === 'vault/a.md'), '元のメモが無くなった');
  });
});

// 新しいメモとして戻した下書きのタブが、出していない方のペインにあるときに読み直しが起きても、元のパスを失わない
//   （relink_orphans が今のペインのタブだけを見て、orphan_drafts から外していた）
describe('分割しているときの、元のファイルが見つからない下書き', () => {
  let app;
  before(async () => {
    app = await App.launch({ files: { 'a.md': '元の本文\n', 'c.md': 'c\n' } });
  });
  after(() => app?.kill());
  const saved = () => {
    try {
      return app.appFile('ui-state.json').drafts ?? [];
    } catch {
      return []; // 書きかけ
    }
  };

  it('（jade-rs）新しいメモで戻した下書きのタブが出していない方のペインにあっても、読み直しで元のパスを失わない', async () => {
    await app.openMemo('a');
    await app.select((await app.doc()).length);
    await app.type('追記A');
    await waitUntil(() => saved().some((d) => String(d.body).includes('追記A')), { timeout: 10000, message: '下書きが保存されません' });
    await app.close({ keep: true });
    // 控えを消し、元のファイルを消して起動する（新しいメモで戻る）
    const cache = join(app.appData, 'jade-gpui', 'cache');
    if (existsSync(cache)) for (const f of readdirSync(cache)) rmSync(join(cache, f));
    rmSync(join(app.vault, 'a.md'));
    await app.start();
    await app.waitFor((s) => s.drafts.orphans.some((o) => o.file === 'vault/a.md' && o.open), { timeout: 8000, message: '新しいメモで戻りません' });
    await waitUntil(() => saved().some((d) => d.orphan?.file === 'vault/a.md'), { timeout: 10000, message: '起動の後の下書きに元のパスが無い' });
    // 分割すると、戻した下書きのタブは出していない方のペインに残る
    await app.command('画面を右に分割');
    await app.waitFor((s) => s.statusbar.split && s.drafts.orphans.some((o) => o.file === 'vault/a.md' && !o.open), { message: '戻した下書きのタブが、出していない方のペインにありません' });
    // 外で別のファイルを書いて、読み直させる
    app.write('d.md', 'd\n');
    await app.waitFor((s) => s.memos.some((m) => m.file === 'vault/d.md'), { timeout: EXTERNAL_TIMEOUT, message: '読み直しません' });
    // 今のペインで c に打って、下書きを書かせる
    await app.openMemo('c');
    await app.select((await app.doc()).length);
    await app.type('x');
    await waitUntil(() => saved().some((d) => String(d.body).includes('c\nx')), { timeout: 10000, message: 'c の下書きが保存されません' });
    const a = saved().find((d) => String(d.body).includes('追記A'));
    assert.equal(a?.orphan?.file ?? null, X('vault/a.md', null), `元のパスが下書きから消えた: ${JSON.stringify(saved())}`);
    assert.ok((await app.state()).drafts.orphans.some((o) => o.file === 'vault/a.md'), '新しいメモで戻した下書きが、元のファイルを覚えていない');
  });
});

describe('起動の途中にほかのフォルダの読み直しが終わっても、下書きを失わない', () => {
  let app;
  let slowDir;
  before(async () => {
    app = await App.launch({ files: { 'メモ.md': 'メモの本文\n', 'ほか.md': 'ほかの本文\n' } });
    // 遅いフォルダ（2 つ目のルート）
    slowDir = join(app.dir, 'slow');
    mkdirSync(slowDir);
    writeFileSync(join(slowDir, '遠い.md'), '遠いメモ\n');
  });
  after(() => app?.kill());

  const savedDrafts = () => app.appFile('ui-state.json').drafts ?? [];
  // 一覧の控え（scan_cache.rs が APPDATA\jade-gpui\cache に書く）
  const cacheDir = () => join(app.appData, 'jade-gpui', 'cache');

  it('前回の下書きがタブで戻り、ui-state.json からも消えない', async () => {
    await app.openMemo('メモ');
    await app.select((await app.doc()).length);
    await app.type('消えてはいけない追記');
    await waitUntil(() => {
      try {
        return savedDrafts().some((d) => String(d.body).includes('消えてはいけない追記'));
      } catch {
        return false;
      }
    }, { timeout: 10000, message: '下書きが保存されません' });
    // 速いフォルダ（vault）は控えがある状態にする
    await waitUntil(() => existsSync(cacheDir()) && readdirSync(cacheDir()).some((f) => f.endsWith('.json')), { timeout: 10000, message: '一覧の控えが書かれません' });
    await app.close({ keep: true });

    // 遅いフォルダを足す。控えは無いので、起動時はこれを読み終えるまで、前回のタブの復元を待つ
    app.editUiState((ui) => {
      ui.roots = [{ name: 'vault', dir: app.vault }, { name: 'slow', dir: slowDir }];
    });
    // 速いフォルダは、終了中に変わったことにする（読み直したときに変更を反映し、タブを描き直す）
    app.write('増えた.md', '終了中に増えた\n');
    // 読み直し（2 段目）を遅らせる（Electron 版の KM_TEST_SLOW_ROOT にあたる。jade-rs は全部のルートの 2 段目を遅らせる）
    app.env.JADE_TEST_SLOW_LOAD_MS = '4000';
    await app.start();

    const back = await app.waitFor((s) => s.tabs.some((t) => t.file === 'vault/メモ.md') && s.doc?.file === 'vault/メモ.md', { timeout: 10000, message: '前回の下書きがタブで戻りません' });
    assert.equal(back.doc.text, X('メモの本文\n消えてはいけない追記', 'メモの本文\n'));
    assert.ok(savedDrafts().some((d) => String(d.body).includes('消えてはいけない追記')), 'ui-state.json から下書きが消えた');
  });
});
