// 保存（メモのファイルの書き込みそのもの）を、画面のスレッドの外で行う（R162 の 3）。前は Ctrl+S・自動保存・ステータスの変更の
//   たびに、ファイルを画面のスレッドで書いていたので、ディスクが混むと、その間画面が止まった（ディスクを 300ms 遅く見せかけると
//   約 300ms）。保存を裏へ出すと、書いている間にも打てる・閉じる・名前を変えるなどが来るので、その組を 1 つずつ確かめる。
//   守ること（親と決めた形）:
//   - 書き終えたとき、書いた時の版と今の版が同じときだけ保存済みにする（書いている間に打った字は未保存のまま・消えない）
//   - 同じファイルへの書き込みは、頼んだ順に 1 つずつ。外からの書き換えとの食い違いは、書く直前に、書くスレッドで確かめる
//   - 名前の変更・移動・削除・タブを閉じるは、書いている保存を、画面のスレッドを塞がずに待ってから行う
//   - 窓を閉じるときは書き終えるまで待つ。落ちても、ファイルは前の中身か新しい中身のどちらかで、下書きが戻る
//   ディスクの遅れは JADE_E2E_SLOW_DISK_MS（jade_core::slow_io）。止まりの上限は、削除（delete-stall.test.mjs）と同じ 100ms を
//   3 回の一番短いもので
import assert from 'node:assert/strict';
import { chmodSync, readdirSync } from 'node:fs';
import { join } from 'node:path';
import { describe, it, withApp, waitUntil } from '../lib.mjs';

const LIMIT_MS = 100;
const TRIES = 3;
const SLOW = { JADE_E2E_SLOW_DISK_MS: '300' };
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const memos = (n) => Object.fromEntries(Array.from({ length: n }, (_, i) => [`メモ${i}.md`, `# メモ${i}\n元の本文 ${i}\n`]));
const opts = (n = 3, prefs = null) => ({ files: { ...memos(n), '箱/置き.md': '# 置き\n' }, env: SLOW, ...(prefs ? { prefs } : {}) });

/// fn(i) の間の止まりを 3 回測り、一番短いものが上限より短いこと
async function shortest(app, what, fn) {
  const all = [];
  for (let i = 0; i < TRIES; i++) {
    await sleep(900); // 前の回の書き込み（画面の状態・下書き）を終えてから測る
    await app.stall();
    await fn(i);
    all.push(await app.stall());
  }
  assert.ok(Math.min(...all) < LIMIT_MS, `${what}で、画面が ${all.map((x) => x.toFixed(0)).join('・')}ms 止まった（${TRIES} 回の一番短いものの上限 ${LIMIT_MS}ms）`);
}

/// メモを開き、本文を text にする（未保存）
async function edit(app, i, text) {
  await app.openMemo(`メモ${i}`, `vault/メモ${i}.md`);
  await app.setDoc(text, 0);
  await app.waitFor((s) => s.doc?.dirty, { message: '未保存になる' });
}

const saved = (app) => app.waitFor((s) => s.doc && !s.doc.dirty, { timeout: 10000, message: '保存が済む' });

describe('保存を画面のスレッドの外で書く', () => {
  it('（jade-rs）Ctrl+S の保存で、ファイルを書くのを画面のスレッドで待たない', () =>
    withApp(opts(), async (app) => {
      await shortest(app, 'Ctrl+S の保存', async (i) => {
        await edit(app, i, `# メモ${i}\n書き換えた ${i}\n`);
        await sleep(900);
        await app.stall();
        await app.key('Ctrl+S');
        await saved(app);
      });
      for (let i = 0; i < TRIES; i++) assert.equal(app.file(`メモ${i}.md`), `# メモ${i}\n書き換えた ${i}\n`);
    }));

  it('（jade-rs）ステータスを変えても、ファイルを書くのを画面のスレッドで待たない', () =>
    withApp(opts(), async (app) => {
      await app.openMemo('メモ0', 'vault/メモ0.md');
      const labels = ['完了', '保留', '中止'];
      await shortest(app, 'ステータスの変更', async (i) => {
        const before = app.file('メモ0.md');
        await app.command(`このメモのステータス: ${labels[i]}`);
        await app.waitFile('メモ0.md', (t) => t != null && t !== before, { timeout: 10000 });
      });
    }));

  // 書いている間に打った字は、書き終えても未保存のまま残り、次の保存で書かれる（書いた版と今の版が違うので、保存済みにしない）
  it('（jade-rs）保存を書いている間に打っても、打った字は消えず、未保存のまま。次の保存で書かれる', () =>
    withApp(opts(), async (app) => {
      await edit(app, 0, '# メモ0\n一つ目\n');
      await app.key('Ctrl+S');
      await app.key('End');
      await app.type('打った');
      await app.waitFile('メモ0.md', (t) => t === '# メモ0\n一つ目\n', { timeout: 10000 });
      await sleep(500);
      const s = await app.state();
      assert.ok(s.doc.dirty, '書いている間に打ったのに、保存済みになった');
      assert.match(s.doc.text, /打った/, '書いている間に打った字が消えた');
      assert.ok(!app.file('メモ0.md').includes('打った'));
      await app.key('Ctrl+S');
      await saved(app);
      assert.match(app.file('メモ0.md'), /打った/);
    }));

  it('（jade-rs）続けて 3 回保存すると、最後の中身が書かれ、食い違いにならない', () =>
    withApp(opts(), async (app) => {
      await app.openMemo('メモ0', 'vault/メモ0.md');
      for (const n of ['一', '二', '三']) {
        await app.setDoc(`# メモ0\n版その${n}\n`, 0);
        await app.key('Ctrl+S');
      }
      await saved(app);
      await sleep(1000);
      const s = await app.state();
      assert.equal(app.file('メモ0.md'), '# メモ0\n版その三\n');
      assert.ok(!s.doc.dirty && !s.ask, `食い違いの確認が出た・未保存のまま: ${JSON.stringify(s.ask)}`);
      assert.ok(!s.files?.outdated, '自分の保存を、ほかのアプリでの更新と取り違えた');
    }));

  // 食い違いの確かめは、書く直前に、書くスレッドで行う。待っている間の外の書き換えを踏みつぶさない
  it('（jade-rs）保存を待っている間にほかのアプリで書き換わったら、食い違いとして知らせ、外の中身を踏みつぶさない', () =>
    withApp(opts(), async (app) => {
      await edit(app, 0, '# メモ0\n一つ目\n');
      await app.key('Ctrl+S'); // 1 つ目を書いている間に
      await app.key('End');
      await app.type('二つ目');
      await app.key('Ctrl+S'); // 2 つ目を頼み（1 つ目の後に並ぶ）
      await app.waitFile('メモ0.md', (t) => t === '# メモ0\n一つ目\n', { timeout: 10000 });
      app.write('メモ0.md', '# メモ0\n外で書いた\n'); // 2 つ目が書く前に、外で書き換える
      await app.waitFor((s) => s.ask, { timeout: 10000, message: '食い違いの確認が出る' });
      assert.equal(app.file('メモ0.md'), '# メモ0\n外で書いた\n', '外で書き換えた中身を、保存が踏みつぶした');
      assert.match((await app.state()).doc.text, /二つ目/, '編集中の中身が消えた');
    }));

  // 保存を書いている間に、ほかのアプリで書き換わった: 書く直前の確かめで食い違いになり、上書きするかを聞く。キャンセルすれば
  //   ディスクはほかのアプリの新しい中身のまま、編集中の字も残る
  it('（jade-rs）保存を書いている間にほかのアプリで書き換わると、上書きを確かめ、キャンセルでディスクの新しい中身が残る', () =>
    withApp(opts(), async (app) => {
      await edit(app, 0, '# メモ0\n打った本文\n');
      await app.key('Ctrl+S');
      await sleep(100);
      app.write('メモ0.md', '# メモ0\n外で書いた新しい中身\n');
      const s = await app.waitFor((s) => s.ask, { timeout: 10000, message: '上書きの確認が出る' });
      assert.ok(s.ask.buttons.includes('上書きする'), JSON.stringify(s.ask));
      await app.click('ask:キャンセル');
      await sleep(800);
      assert.equal(app.file('メモ0.md'), '# メモ0\n外で書いた新しい中身\n', 'キャンセルしたのに、ディスクの新しい中身が消えた');
      const after = await app.state();
      assert.ok(after.doc.dirty && /打った本文/.test(after.doc.text), '編集中の字が消えた');
    }));

  // 帯（ほかのアプリで更新されました）を「このまま編集」で閉じてから保存しても、上書きを確かめる（裏で書く前の確かめ）。
  //   キャンセルすれば、ディスクの新しい中身が残る
  it('（jade-rs）帯を「このまま編集」で閉じてから保存すると、上書きを確かめ、キャンセルでディスクの新しい中身が残る', () =>
    withApp(opts(), async (app) => {
      await edit(app, 0, '# メモ0\n打った本文\n');
      await sleep(300);
      app.write('メモ0.md', '# メモ0\n外で書いた新しい中身\n');
      await app.waitFor((s) => s.files.outdated, { timeout: 10000, message: '帯が出る' });
      await app.click('#od-dismiss-0');
      await app.waitFor((s) => !s.files.outdated, { message: '帯が閉じる' });
      await app.key('Ctrl+S');
      const s = await app.waitFor((s) => s.ask, { timeout: 10000, message: '上書きの確認が出る' });
      assert.ok(s.ask.buttons.includes('上書きする'), JSON.stringify(s.ask));
      await app.click('ask:キャンセル');
      await sleep(800);
      assert.equal(app.file('メモ0.md'), '# メモ0\n外で書いた新しい中身\n', 'キャンセルしたのに、ディスクの新しい中身が消えた');
      assert.ok((await app.state()).doc.dirty, '保存しなかったのに保存済みになった');
    }));

  it('（jade-rs）保存を書いている途中に窓を閉じても、書き終えてから終わり、起動し直すと保存した中身で開く', () =>
    withApp(opts(), async (app) => {
      await edit(app, 0, '# メモ0\n閉じる前に保存\n');
      await app.key('Ctrl+S');
      await app.close({ keep: true });
      assert.equal(app.file('メモ0.md'), '# メモ0\n閉じる前に保存\n', '書き終える前に終わった');
      await app.start();
      await app.openMemo('メモ0', 'vault/メモ0.md');
      const s = await app.state();
      assert.ok(!s.doc.dirty, '保存したのに、下書き（未保存）として戻った');
    }));

  // 書いている途中にプロセスを殺しても、ファイルは前の中身か新しい中身のどちらか（write_atomic: 一時ファイル → 入れ替え）。
  //   起動し直すと、本文は新しい中身（保存できていればファイル、できていなければ下書き）
  it('（jade-rs）保存を書いている途中にアプリが落ちても、ファイルは壊れず、起動し直すと書いた中身が戻る', () =>
    withApp(opts(), async (app) => {
      await edit(app, 0, '# メモ0\n落ちる前の本文\n');
      await sleep(1200); // 下書き（画面の状態）を書き終える
      await app.key('Ctrl+S');
      await sleep(150);
      app.killing = true;
      app.proc.kill();
      await app.closed;
      const disk = app.file('メモ0.md');
      assert.ok(disk === '# メモ0\n元の本文 0\n' || disk === '# メモ0\n落ちる前の本文\n', `ファイルが前の中身でも新しい中身でもない: ${JSON.stringify(disk)}`);
      app.killing = false;
      await app.start();
      await app.openMemo('メモ0', 'vault/メモ0.md');
      const s = await app.waitFor((s) => s.doc?.file === 'vault/メモ0.md', { message: '開く' });
      assert.match(s.doc.text, /落ちる前の本文/, '落ちた後に、書いた中身が戻らない');
    }));

  // 殺す時点を、保存を頼んでから 0〜450ms の間で無作為に（決まった種で）24 回変えて、同じことを確かめる。書く前・一時ファイルを
  //   書いている途中・入れ替えの前後のどこで落ちても、ファイルは前か新しい中身のどちらかで、起動し直すと新しい中身が戻る
  it('（jade-rs）保存のどの時点で落ちても、ファイルは壊れず、起動し直すと書いた中身が戻る（24 回）', { timeout: 600_000 }, () =>
    withApp(opts(), async (app) => {
      let seed = 20261202;
      const rand = () => {
        seed = (seed * 1103515245 + 12345) % 2147483648;
        return seed / 2147483648;
      };
      const seen = { old: 0, new: 0 };
      for (let i = 0; i < 24; i++) {
        const delay = Math.floor(rand() * 450);
        const prev = app.file('メモ0.md');
        const next = `# メモ0\n${i} 回目に落ちる前の本文\n`;
        await app.openMemo('メモ0', 'vault/メモ0.md');
        await app.setDoc(next, 0);
        await app.waitFor((s) => s.doc?.dirty, { message: '未保存になる' });
        await sleep(1200); // 下書き（画面の状態）を書き終える
        await app.key('Ctrl+S');
        await sleep(delay);
        app.killing = true;
        app.proc.kill();
        await app.closed;
        app.killing = false;
        const disk = app.file('メモ0.md');
        assert.ok(disk === prev || disk === next, `${i} 回目（頼んでから ${delay}ms で落とした）: ファイルが前の中身でも新しい中身でもない: ${JSON.stringify(disk)}`);
        seen[disk === next ? 'new' : 'old'] += 1;
        await app.start();
        await app.openMemo('メモ0', 'vault/メモ0.md');
        const s = await app.waitFor((s) => s.doc?.file === 'vault/メモ0.md', { message: '開く' });
        assert.equal(s.doc.text, next, `${i} 回目（${delay}ms）: 起動し直すと、書いた中身が戻らない`);
        // 戻した下書きを保存して、次の回の前の中身にする
        if (s.doc.dirty) {
          await app.key('Ctrl+S');
          await app.waitFor((s) => s.doc && !s.doc.dirty, { timeout: 10000, message: '保存し直す' });
        }
      }
      // 書く前と書いた後の両方で落としたこと（どちらかに偏ると、確かめていない時点が残る）
      assert.ok(seen.old > 0 && seen.new > 0, `落とした時点が偏った: ${JSON.stringify(seen)}`);
    }));

  it('（jade-rs）書けないファイルの保存は、未保存のまま知らせる', () =>
    withApp(opts(), async (app) => {
      await edit(app, 0, '# メモ0\n書けない\n');
      chmodSync(join(app.vault, 'メモ0.md'), 0o444);
      try {
        await app.key('Ctrl+S');
        await app.waitFor((s) => s.notice?.includes('保存できませんでした') || s.ask, { timeout: 10000, message: '保存できなかった知らせが出る' });
        const s = await app.state();
        assert.ok(s.doc.dirty, '書けなかったのに保存済みになった');
        assert.match(s.doc.text, /書けない/);
      } finally {
        chmodSync(join(app.vault, 'メモ0.md'), 0o666);
      }
    }));

  // 名前の変更・移動・削除・タブを閉じるは、書いている保存を、画面のスレッドを塞がずに待ってから行う
  it('（jade-rs）保存を書いている間に名前を変えても、画面が止まらず、新しい名前のファイルに保存した中身が入る', () =>
    withApp(opts(), async (app) => {
      await shortest(app, '保存の直後の名前の変更', async (i) => {
        await edit(app, i, `# メモ${i}\n名前を変える前 ${i}\n`);
        await sleep(900);
        await app.stall();
        await app.key('Ctrl+S');
        await app.command('このメモの名前を変更');
        await app.key('Ctrl+A');
        await app.type(`改名${i}`);
        await app.key('Enter');
        await app.waitFor((s) => s.doc?.file === `vault/改名${i}.md` && !s.doc.dirty, { timeout: 10000, message: '名前が変わる' });
      });
      for (let i = 0; i < TRIES; i++) {
        assert.ok(!app.exists(`メモ${i}.md`), `古い名前のファイル（メモ${i}.md）が残った・作り直された`);
        assert.equal(app.file(`改名${i}.md`), `# メモ${i}\n名前を変える前 ${i}\n`);
      }
    }));

  it('（jade-rs）保存を書いている間にほかのフォルダへ移しても、画面が止まらず、移した先に保存した中身が入る', () =>
    withApp(opts(), async (app) => {
      await shortest(app, '保存の直後の移動', async (i) => {
        await edit(app, i, `# メモ${i}\n移す前 ${i}\n`);
        await sleep(900);
        await app.stall();
        await app.key('Ctrl+S');
        await app.rightClick(`row:memo:vault/メモ${i}.md`);
        await app.click('menu:ファイルを移動');
        const key = await waitUntil(async () => Object.keys((await app.state()).targets).find((k) => k.startsWith('menu:') && k.replace(/^menu:　*/, '') === '箱'), { message: '移動先に「箱」が無い' });
        await app.click(key);
        await app.waitFor((s) => s.memos.some((m) => m.file === `vault/箱/メモ${i}.md`), { timeout: 10000, message: '移る' });
      });
      await sleep(1000);
      for (let i = 0; i < TRIES; i++) {
        assert.ok(!app.exists(`メモ${i}.md`), `元の場所のファイル（メモ${i}.md）が残った・作り直された`);
        assert.equal(app.file(`箱/メモ${i}.md`), `# メモ${i}\n移す前 ${i}\n`);
      }
    }));

  it('（jade-rs）保存を書いている間に削除しても、画面が止まらず、消したメモが作り直されない', () =>
    withApp(opts(), async (app) => {
      await shortest(app, '保存の直後の削除', async (i) => {
        await edit(app, i, `# メモ${i}\n消す前 ${i}\n`);
        await sleep(900);
        await app.stall();
        await app.key('Ctrl+S');
        await app.command('このメモを削除');
        const x = await app.waitFor((x) => x.ask || !x.memos.some((m) => m.file === `vault/メモ${i}.md`), { timeout: 10000, message: '削除の確認か、一覧から消える' });
        if (x.ask) await app.click(`ask:${x.ask.buttons[0]}`);
        await app.waitFor((x) => !x.ask && !x.memos.some((m) => m.file === `vault/メモ${i}.md`), { timeout: 10000, message: '一覧から消える' });
      });
      await sleep(1500);
      for (let i = 0; i < TRIES; i++) assert.ok(!app.exists(`メモ${i}.md`), `消したメモ（メモ${i}.md）が作り直された`);
    }));

  it('（jade-rs）保存を書いている間にタブを閉じると、画面が止まらず、書き終えてから、破棄を聞かずに閉じる', () =>
    withApp(opts(), async (app) => {
      await shortest(app, '保存の直後にタブを閉じる', async (i) => {
        await edit(app, i, `# メモ${i}\n閉じる前 ${i}\n`);
        await sleep(900);
        await app.stall();
        await app.key('Ctrl+S');
        await app.key('Ctrl+W');
        await app.waitFor((s) => s.ask || !s.tabs.some((t) => t.file === `vault/メモ${i}.md`), { timeout: 10000, message: 'タブが閉じる' });
        const s = await app.state();
        assert.ok(!s.ask, `保存を書いている間に閉じたら、破棄を聞いた: ${JSON.stringify(s.ask)}`);
      });
      for (let i = 0; i < TRIES; i++) assert.equal(app.file(`メモ${i}.md`), `# メモ${i}\n閉じる前 ${i}\n`);
    }));

  // 閉じるのを待っている間に打ったら、書き終えても未保存なので、今と同じく破棄するかを聞く（打った字を黙って捨てない）。
  //   待っている間に、もう一度閉じるを頼んでも、閉じるのは 1 回（聞くのも 1 回）
  it('（jade-rs）閉じるのを待っている間に打ったら破棄を聞き、2 回閉じるを頼んでも 1 回だけ聞く', () =>
    withApp(opts(), async (app) => {
      await edit(app, 0, '# メモ0\n閉じる前\n');
      await app.key('Ctrl+S');
      await app.key('Ctrl+W');
      await app.key('End');
      await app.type('待つ間に打った');
      await app.key('Ctrl+W');
      const s = await app.waitFor((s) => s.ask, { timeout: 10000, message: '破棄の確認が出る' });
      assert.ok(s.ask.buttons.includes('キャンセル'));
      await app.click('ask:キャンセル');
      await sleep(800);
      const after = await app.state();
      assert.ok(!after.ask, '破棄の確認が 2 回出た');
      assert.ok(after.tabs.some((t) => t.file === 'vault/メモ0.md'), 'キャンセルしたのにタブが閉じた');
      assert.match(after.doc.text, /待つ間に打った/);
      assert.equal(app.file('メモ0.md'), '# メモ0\n閉じる前\n');
    }));

  it('（jade-rs）自動保存と手の保存が重なっても、最後の中身が書かれ、食い違いにならない', () =>
    withApp(opts(3, { autoSave: true, autoSaveDelay: 0.5 }), async (app) => {
      await edit(app, 0, '# メモ0\n自動で\n');
      await sleep(550); // 自動保存が書き始めた頃に
      await app.key('End');
      await app.type('手でも');
      await app.key('Ctrl+S');
      await app.waitFile('メモ0.md', (t) => t.includes('手でも'), { timeout: 10000 });
      await saved(app);
      await sleep(1500);
      const s = await app.state();
      assert.ok(!s.ask && !s.doc.dirty && !s.files?.outdated, `食い違い・未保存・外の更新の帯: ${JSON.stringify({ ask: s.ask, dirty: s.doc.dirty, outdated: s.files?.outdated })}`);
    }));

  // 書き終えたときの印は、書いた版と書いた本文で落とす（今の本文で落とすと、書いている間に打った字まで保存済みになり、自動保存
  //   されない。R164 の saved_text と合わせたときの継ぎ目。Buffer::mark_saved_as）
  it('（jade-rs）自動保存を書いている間に打った字は、書き終えても未保存のまま、次の自動保存で書かれる', () =>
    withApp(opts(3, { autoSave: true, autoSaveDelay: 0.5 }), async (app) => {
      await edit(app, 0, '# メモ0\n一つ目\n');
      // 自動保存が書き始める（0.5 秒後）のを待ち、書いている間（300ms）に打つ
      await sleep(650);
      await app.key('Ctrl+End');
      await app.type('書く間に打った');
      await app.waitFile('メモ0.md', (t) => t === '# メモ0\n一つ目\n', { timeout: 10000 });
      const s = await app.state();
      assert.ok(s.doc.dirty || app.file('メモ0.md').includes('書く間に打った'), '書いている間に打った字が、書かれていないのに保存済みになった');
      await app.waitFile('メモ0.md', (t) => t.includes('書く間に打った'), { timeout: 10000 });
      await saved(app);
    }));

  // 保存を書いている間にステータスを外し、続けて打って保存した: 頼んだ順（ステータス → 保存）に当たり、保存が済んだ時に、
  //   ファイルと編集欄（frontmatter を含む）が同じ（遅いディスクの無作為の操作の種 20261203 の 171 回目で破れた形）
  it('（jade-rs）保存を書いている間にステータスを外して、打って保存すると、保存が済んだ時にファイルと編集欄が同じ', () =>
    withApp({ files: { 'メモ0.md': '---\nstatus: dropped\n---\n# メモ0\n本文\n' }, env: SLOW }, async (app) => {
      await app.openMemo('メモ0', 'vault/メモ0.md');
      await app.key('Ctrl+End');
      await app.type('一');
      await app.key('Ctrl+S');
      await app.command('このメモのステータスを外す');
      await app.type('二');
      await app.key('Ctrl+S');
      const s = await app.waitFor((s) => s.doc && !s.doc.dirty, { timeout: 10000, message: '保存が済む' });
      assert.equal(app.file('メモ0.md'), s.doc.text, '保存が済んだのに、ファイルと編集欄が違う');
      await sleep(2000);
      const later = await app.state();
      assert.equal(app.file('メモ0.md'), later.doc.text, '落ち着いた後も、ファイルと編集欄が違う');
      assert.ok(!later.doc.text.includes('status'), 'ステータスが外れていない');
    }));

  // 書いている間に打って、元に戻して書いている本文と同じに戻した: 書き終えたら保存済み（R164: 保存した本文と同じなら未保存でない）。
  //   書いた本文を saved_text にする（Buffer::mark_saved_as）。書く前の本文のままだと、未保存のまま残る
  it('（jade-rs）保存を書いている間に打って、元に戻して書いている本文に戻すと、書き終えたら保存済みになる', () =>
    withApp(opts(), async (app) => {
      await edit(app, 0, '# メモ0\n書く本文\n');
      await app.key('Ctrl+S');
      await app.key('Ctrl+End');
      await app.type('一時');
      await app.key('Ctrl+Z');
      await app.waitFile('メモ0.md', (t) => t === '# メモ0\n書く本文\n', { timeout: 10000 });
      await sleep(500);
      const s = await app.state();
      assert.equal(s.doc.text, '# メモ0\n書く本文\n');
      assert.ok(!s.doc.dirty, '書いた本文と同じ本文に戻したのに、未保存のまま');
    }));

  // 書いている間に元に戻して、書く前の本文に戻した: ファイルは書いた本文なので、未保存（R164 の saved_text を書いた本文にする）
  it('（jade-rs）保存を書いている間に、書く前の本文まで元に戻すと、未保存のまま', () =>
    withApp(opts(), async (app) => {
      await app.openMemo('メモ0', 'vault/メモ0.md');
      const before = (await app.state()).doc.text;
      await app.key('Ctrl+End');
      await app.type('足した');
      await app.key('Ctrl+S');
      await app.key('Ctrl+Z');
      await app.waitFile('メモ0.md', (t) => t.includes('足した'), { timeout: 10000 });
      await sleep(500);
      const s = await app.state();
      assert.equal(s.doc.text, before);
      assert.ok(s.doc.dirty, 'ファイルは書いた本文（足した）なのに、書く前の本文に戻した編集欄が保存済みになった');
    }));

  // 打ち続けている間に自動保存が積み重なっても、打つのを止めれば、最後の中身が必ず書かれ、保存済みになる
  it('（jade-rs）遅いディスクで打ち続けても、打つのを止めると最後の中身が書かれ、保存済みになる', () =>
    withApp(opts(3, { autoSave: true, autoSaveDelay: 0.5 }), async (app) => {
      await app.openMemo('メモ0', 'vault/メモ0.md');
      await app.key('Ctrl+End');
      for (let i = 0; i < 20; i++) {
        await app.type(`${i % 10}`);
        await sleep(200);
      }
      const want = (await app.state()).doc.text;
      await app.waitFor((s) => s.doc && !s.doc.dirty, { timeout: 5000, message: '打つのを止めても、保存済みにならない' });
      assert.ok(app.file('メモ0.md').endsWith(want.slice(-20)), '最後の中身が書かれていない');
    }));

  it('（jade-rs）分割の両方に同じメモを出して、それぞれから保存しても、食い違い・外の更新の帯にならない', () =>
    withApp(opts(), async (app) => {
      await app.openMemo('メモ0', 'vault/メモ0.md');
      await app.key('Ctrl+\\');
      await app.waitFor((s) => s.other_tabs !== null, { message: '分割できる' });
      await app.openMemo('メモ0', 'vault/メモ0.md');
      await app.setDoc('# メモ0\n右から\n', 0);
      await app.key('Ctrl+S');
      await app.key('Ctrl+Alt+Left');
      await app.waitFor((s) => s.active_left === true, { message: '左のペインへ移る' });
      await app.openMemo('メモ0', 'vault/メモ0.md');
      await app.key('Ctrl+End');
      await app.type('左から');
      await app.key('Ctrl+S');
      await app.waitFile('メモ0.md', (t) => t.includes('左から'), { timeout: 10000 });
      await saved(app);
      await sleep(1000);
      const s = await app.state();
      assert.ok(!s.ask && !s.files?.outdated, `食い違い・外の更新の帯: ${JSON.stringify({ ask: s.ask, outdated: s.files?.outdated })}`);
    }));

  it('（jade-rs）保存を書いている間に元に戻すと、戻した中身は未保存のまま。次の保存で戻した中身が書かれる', () =>
    withApp(opts(), async (app) => {
      await app.openMemo('メモ0', 'vault/メモ0.md');
      await app.key('Ctrl+End');
      await app.type('足した');
      await app.key('Ctrl+S');
      await app.key('Ctrl+Z');
      await app.waitFile('メモ0.md', (t) => t.includes('足した'), { timeout: 10000 });
      await sleep(500);
      const s = await app.state();
      assert.ok(!s.doc.text.includes('足した'), '元に戻した字が戻った');
      assert.ok(s.doc.dirty, '元に戻したのに保存済みになった（ファイルは戻す前の中身）');
      await app.key('Ctrl+S');
      await saved(app);
      assert.ok(!app.file('メモ0.md').includes('足した'));
    }));

  // 新しいメモの最初の保存を書いている間に、題を変えて保存した: 題は打ったとおりになり、ファイルはその名前の 1 つだけ
  //   （書き終えたときに、本文の 1 行目から決めた名前で、打った題を上書きしない。名前がずれない）
  it('（jade-rs）新しいメモの最初の保存を書いている間に題を変えて保存すると、ファイルは打った題の名前の 1 つだけ', () =>
    withApp(opts(), async (app) => {
      const before = readdirSync(app.vault).filter((f) => f.endsWith('.md')).length;
      await app.key('Ctrl+N');
      await app.type('本文の一行目');
      await app.key('Ctrl+S');
      await app.click('title');
      await app.key('Ctrl+A');
      await app.type('題を変えた');
      await app.key('Ctrl+S');
      await app.waitFor(() => app.exists('題を変えた.md'), { timeout: 10000, message: '打った題の名前のファイルができる' });
      await sleep(1500);
      const all = readdirSync(app.vault).filter((f) => f.endsWith('.md'));
      assert.equal(all.length, before + 1, `ファイルが二重にできた: ${all.join('・')}`);
      const s = await app.state();
      assert.equal(s.doc.file, 'vault/題を変えた.md');
      assert.equal(s.doc.title, '題を変えた', '題の欄が、打った題からずれた');
      assert.ok(!s.doc.dirty && !s.ask, `未保存・確認が残った: ${JSON.stringify({ dirty: s.doc.dirty, ask: s.ask })}`);
      assert.match(app.file('題を変えた.md'), /本文の一行目/);
    }));

  // 新しいメモの最初の保存を書いている間に、もう 1 回保存・タブを閉じる・もう 1 つ新しいメモを作っても、ファイルは 1 つずつ
  it('（jade-rs）新しいメモの最初の保存を書いている間に、もう一度保存・閉じる・次の新しいメモを作っても、ファイルが二重にできない', () =>
    withApp(opts(), async (app) => {
      const before = readdirSync(app.vault).filter((f) => f.endsWith('.md')).length;
      await app.key('Ctrl+N');
      await app.type('新しい一つ目');
      await app.key('Ctrl+S');
      await app.key('Ctrl+S');
      await app.key('Ctrl+W');
      await app.key('Ctrl+N');
      await app.type('新しい二つ目');
      await app.key('Ctrl+S');
      await app.waitFor(() => app.exists('新しい一つ目.md') && app.exists('新しい二つ目.md'), { timeout: 10000, message: '2 つのメモが保存される' });
      await sleep(1500);
      const all = readdirSync(app.vault).filter((f) => f.endsWith('.md'));
      assert.equal(all.length, before + 2, `ファイルが二重にできた: ${all.join('・')}`);
      const s = await app.state();
      assert.ok(!s.ask, `破棄の確認が出た: ${JSON.stringify(s.ask)}`);
      assert.ok(!s.tabs.some((t) => t.file === 'vault/新しい一つ目.md'), '閉じた新しいメモのタブが残った');
    }));
});
