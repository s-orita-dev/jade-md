// 一覧の右クリックのメニューからの削除で、画面が固まらない（R116）。
//   OS のごみ箱へ移す呼び出し（trash::delete）は、そのプロセスで初めての 1 回が 94〜186ms、2 回目から約 21ms かかる
//   （この PC のローカルのディスク・メモ 3,000 件の Vault で、アプリの中で測った値。共有フォルダの上ではもっと長くなりうる）。
//   それを画面のスレッドで待っていたので、削除を押すと画面が止まった。E2E のごみ箱は名前を変えるだけで速いので、
//   JADE_E2E_SLOW_TRASH_MS で、測った値より長い 300ms を見せかけて確かめる（e2e_outside.rs の trash）
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { describe, it, withApp } from '../lib.mjs';

// 画面のスレッドが 1 回でふさがってよい長さの上限。人が「押してすぐ応えた」と感じる長さの目安が 100ms
//   （Nielsen の応答時間の 3 つの目安の 1 つ目。RAIL の「入力への応答は 100ms 以内」も同じ）。
//   何もしていなくても、計器には OS のタイマーの粗さ・1 コマを描く時間の分（16ms ほど）が出る（lib.mjs の stall）
const LIMIT_MS = 100;
const SLOW_TRASH_MS = 300;
const MANY = 3000;
const TRIES = 3;

// 大きい Vault（フォルダ・タグ・リンク・添付つき）。消すメモ・フォルダは、一覧の上の方に出るよう「a」「b」に置く
function bigVault() {
  const files = { 'a/二つ目.md': '# 二つ目\n', 'a/消す.md': '# 消す\n消すメモ #消す\n' };
  for (let i = 0; i < TRIES; i++) {
    files[`a/消す${i}.md`] = `# 消す${i}\n消すメモ #消す\n`;
    files[`a/開く${i}.md`] = `# 開く${i}\n開いて消すメモ\n`;
    files[`b${i}/中.md`] = '# 中\n';
    files[`b${i}/下/奥.md`] = '# 奥\n';
  }
  for (let i = 0; i < MANY; i++) {
    const k = String(i).padStart(5, '0');
    files[`資料/フォルダ${i % 40}/下${i % 7}/メモ${k}.md`] = `---\ntags: [タグ${i % 30}]\n---\n# メモ${k}\n本文 ${k}。[[メモ${String((i + 1) % MANY).padStart(5, '0')}]] と #話題${i % 40}\n${'- 項目\n'.repeat(i % 10)}`;
  }
  for (let i = 0; i < 20; i++) files[`添付/絵${i}.svg`] = `<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64"><rect width="64" height="64" fill="#${(0x335577 + i * 0x101010).toString(16).slice(-6)}"/></svg>`;
  return files;
}
const MEMOS = MANY + 2 + TRIES * 4;

const opts = () => ({ files: bigVault(), env: { JADE_E2E_SLOW_TRASH_MS: String(SLOW_TRASH_MS) } });

async function ready(app) {
  await app.waitFor((s) => s.memos.length === MEMOS, { timeout: 60000, message: `メモが ${MEMOS} 件読める` });
  await app.target('row:memo:vault/a/消す.md');
}

// fn の間の、画面のスレッドの止まりの最大（ミリ秒）
async function stallOf(app, fn) {
  await app.stall();
  await fn();
  return app.stall();
}

// 同じ操作を TRIES 回（i = 0, 1, …。毎回ちがうメモ・フォルダを消す）行い、止まりの一番短いものが上限に収まるか。
//   止まりは、同時に回るほかの E2E のアプリが CPU を使うと、OS が画面のスレッドを待たせる分だけ伸びる
//   （-Repeat 5 で、直した後でも 1 回だけ 106〜227ms が出た。1 つだけで回すと 21〜27ms）。不具合のときは、ごみ箱へ移す
//   呼び出しを待つので毎回 SLOW_TRASH_MS より長く止まる。一番短いもので比べれば、混み具合の揺れでは落ちず、不具合では必ず落ちる
async function assertNoStall(app, what, fn) {
  const all = [];
  for (let i = 0; i < TRIES; i++) all.push(await fn(i));
  const best = Math.min(...all);
  assert.ok(best < LIMIT_MS, `${what}で、画面が ${all.map((x) => x.toFixed(0)).join('・')}ms 止まった（${TRIES} 回の一番短いものの上限 ${LIMIT_MS}ms）`);
}

describe('右クリックのメニューからの削除で、画面が固まらない', () => {
  it('（jade-rs）開いていないメモを右クリックから削除しても、画面が止まらず、ごみ箱へ移り、元に戻せる', () =>
    withApp(opts(), async (app) => {
      await ready(app);
      await assertNoStall(app, 'メニューを開く間', (i) =>
        stallOf(app, async () => {
          await app.rightClick(`row:memo:vault/a/消す${i}.md`);
          await app.target('menu:メモを削除');
          await app.key('Escape');
          await app.waitFor((s) => !s.targets['menu:メモを削除'], { message: 'メニューが閉じる' });
        }));
      await assertNoStall(app, '削除を押してから一覧から消えるまで', (i) =>
        stallOf(app, async () => {
          await app.rightClick(`row:memo:vault/a/消す${i}.md`);
          await app.click('menu:メモを削除');
          await app.waitFor((s) => !s.rows.includes(`memo:vault/a/消す${i}.md`) && s.notice?.includes(`消す${i}`), { message: '一覧から消え、お知らせが出る' });
        }));
      assert.ok(!app.exists('a/消す0.md'), '消す0.md が残っている');
      assert.deepEqual(app.trashed(), Array.from({ length: TRIES }, (_, i) => `消す${i}.md`));
      await app.click('notice:元に戻す');
      const last = TRIES - 1;
      await app.waitFor((s) => s.rows.includes(`memo:vault/a/消す${last}.md`), { message: '元に戻すと一覧に戻る' });
      assert.equal(app.file(`a/消す${last}.md`), `# 消す${last}\n消すメモ #消す\n`);
    }));

  it('（jade-rs）タブに出ているメモを右クリックから削除しても、画面が止まらず、タブが閉じる', () =>
    withApp(opts(), async (app) => {
      await ready(app);
      await assertNoStall(app, 'タブに出ているメモの削除', async (i) => {
        const file = `vault/a/開く${i}.md`;
        await app.openMemo(`開く${i}`, file);
        return stallOf(app, async () => {
          await app.rightClick(`row:memo:${file}`);
          await app.click('menu:メモを削除');
          await app.waitFor((s) => s.doc?.file !== file && !s.rows.includes(`memo:${file}`), { message: 'タブが閉じ、一覧から消える' });
        });
      });
      const s = await app.state();
      assert.ok(!s.tabs.some((t) => t.file.startsWith('vault/a/開く')), 'タブが残っている');
      assert.equal(app.trashed().length, TRIES);
    }));

  it('（jade-rs）保存していない変更のあるメモを、確かめてから削除しても、画面が止まらない', () =>
    withApp(opts(), async (app) => {
      await ready(app);
      await assertNoStall(app, '未保存のメモの削除', async (i) => {
        const file = `vault/a/開く${i}.md`;
        await app.openMemo(`開く${i}`, file);
        await app.setDoc(`# 開く${i}\n開いて消すメモ\nまだ保存していない\n`);
        await app.waitFor((s) => s.doc?.dirty, { message: '未保存になる' });
        await app.rightClick(`row:memo:${file}`);
        await app.click('menu:メモを削除');
        await app.waitFor((s) => s.ask?.buttons?.includes('削除する'), { message: '未保存の確認が出る' });
        return stallOf(app, async () => {
          await app.click('ask:削除する');
          await app.waitFor((s) => !s.ask && s.doc?.file !== file && !s.rows.includes(`memo:${file}`), { message: 'タブが閉じ、一覧から消える' });
        });
      });
      assert.equal(app.trashed().length, TRIES);
      // 消している途中に入った自動保存の予約で、消したファイルが作り直されない
      await new Promise((r) => setTimeout(r, 1500));
      for (let i = 0; i < TRIES; i++) assert.ok(!app.exists(`a/開く${i}.md`), `消した開く${i}.md が作り直された`);
    }));

  it('（jade-rs）フォルダを右クリックから削除しても、画面が止まらない', () =>
    withApp(opts(), async (app) => {
      await ready(app);
      await assertNoStall(app, 'フォルダの削除', async (i) => {
        await app.rightClick(`row:dir:vault/b${i}`);
        await app.click('menu:フォルダを削除');
        await app.waitFor((s) => s.ask?.buttons?.includes('削除する'), { message: '確認が出る' });
        return stallOf(app, async () => {
          await app.click('ask:削除する');
          await app.waitFor((s) => !s.ask && !s.rows.includes(`dir:vault/b${i}`), { message: '一覧から消える' });
        });
      });
      assert.deepEqual(app.trashed(), Array.from({ length: TRIES }, (_, i) => `b${i}`));
    }));

  // 削除を画面のスレッドの外へ出しても、順序が入れ替わって壊れない
  it('（jade-rs）続けて 2 つ消すと、両方ごみ箱へ移り、元に戻すは後に消したメモを戻す', () =>
    withApp(opts(), async (app) => {
      await ready(app);
      await app.rightClick('row:memo:vault/a/消す.md');
      await app.click('menu:メモを削除');
      await app.rightClick('row:memo:vault/a/二つ目.md');
      await app.click('menu:メモを削除');
      await app.waitFor((s) => !s.rows.includes('memo:vault/a/消す.md') && !s.rows.includes('memo:vault/a/二つ目.md'), { message: '両方が一覧から消える' });
      assert.deepEqual(app.trashed(), ['二つ目.md', '消す.md']);
      const s = await app.waitFor((s) => s.notice?.includes('二つ目'), { message: '後に消したメモのお知らせ' });
      assert.match(s.notice, /「二つ目」を削除しました/);
      await app.click('notice:元に戻す');
      await app.waitFor((s) => s.rows.includes('memo:vault/a/二つ目.md'), { message: '二つ目が戻る' });
      assert.ok(!app.exists('a/消す.md'), '先に消したメモまで戻った');
    }));

  it('（jade-rs）同じメモを、消し終わる前にもう一度消しても、1 回だけ消え、失敗のお知らせが出ない', () =>
    withApp(opts(), async (app) => {
      await ready(app);
      await app.rightClick('row:memo:vault/a/消す.md');
      await app.click('menu:メモを削除');
      await app.rightClick('row:memo:vault/a/消す.md');
      await app.click('menu:メモを削除');
      const s = await app.waitFor((s) => !s.rows.includes('memo:vault/a/消す.md') && s.notice, { message: '一覧から消え、お知らせが出る' });
      assert.match(s.notice, /「消す」を削除しました/);
      assert.deepEqual(app.trashed(), ['消す.md']);
    }));

  it('（jade-rs）消した直後に元に戻す・同じ名前で作り直すができる', () =>
    withApp(opts(), async (app) => {
      await ready(app);
      await app.rightClick('row:memo:vault/a/消す.md');
      await app.click('menu:メモを削除');
      await app.click('notice:元に戻す');
      await app.waitFor(() => app.exists('a/消す.md'), { message: '元に戻すと、ファイルが戻る' });
      assert.equal(app.file('a/消す.md'), '# 消す\n消すメモ #消す\n');
      // 戻したメモは、戻した後に読んだ一覧が当たると開く（undo.rs の pending_open）。一覧の行を待つのでは足りない: 消した後の
      //   読み直しがまだ当たっていなければ、行は一度も消えておらず、すぐ通る。その後に、戻す前に読んだ古い結果が当たると、
      //   行が一度消え、右クリックが空を押す。下の 2 回目の削除の「一覧から消える」も、ごみ箱へ移す前に古い結果で通り、
      //   作り直したファイルを、遅れて動いた 2 回目の削除がごみ箱へ移した（どちらも PC が混んでいるときに落ちた。2026-12-12）。
      //   開くのは、戻した後に読んだ結果が当たったときだけで、読み直しは 1 つずつなので、その後に戻す前の古い結果は来ない
      await app.waitFor((s) => s.doc?.file === 'vault/a/消す.md' && s.rows.includes('memo:vault/a/消す.md'), { message: '戻したメモが開き、一覧に戻る' });
      // もう一度消してから、同じ名前のファイルを作る（外のアプリで作ったのと同じ）。後から消えない
      await app.rightClick('row:memo:vault/a/消す.md');
      await app.click('menu:メモを削除');
      await app.waitFor((s) => !s.rows.includes('memo:vault/a/消す.md'), { message: '一覧から消える' });
      app.write('a/消す.md', '# 消す\n作り直した\n');
      await app.waitFor((s) => s.rows.includes('memo:vault/a/消す.md'), { message: '作り直したメモが一覧に出る' });
      await new Promise((r) => setTimeout(r, 800));
      assert.equal(app.file('a/消す.md'), '# 消す\n作り直した\n');
    }));
});

// ごみ箱へ移している間（OS の呼び出しが長いとき。共有フォルダなど）の、ほかの操作との順序（R116 のレビュー）。
//   移すのを画面のスレッドの外へ出したので、その間にほかの操作が入る。2 秒に見せかけて、その間に操作する
describe('ごみ箱へ移している間の操作で、内容が失われない', () => {
  const SLOW_MS = 2000;
  const BODY = '# 消す\n消すメモ\n';
  const small = (env = {}, prefs = null) => ({
    files: { 'a/消す.md': BODY, 'a/残す.md': '# 残す\n', 'b/中.md': '# 中\n' },
    env: { JADE_E2E_SLOW_TRASH_MS: String(SLOW_MS), ...env },
    ...(prefs ? { prefs } : {}),
  });
  const trashedText = (app) => readFileSync(join(app.appData, 'jade-gpui', 'e2e-trash', '消す.md'), 'utf8');

  // 開いたメモを右クリックから消し、移している途中に（まだ開いていれば）本文を変える。edit(app) は変えた後にすること
  async function deleteWhileEditing(app, edit) {
    await app.openMemo('消す', 'vault/a/消す.md');
    await app.rightClick('row:memo:vault/a/消す.md');
    await app.click('menu:メモを削除');
    const s = await app.state();
    if (s.doc?.file === 'vault/a/消す.md') await edit(app);
    await app.waitFor((x) => !x.rows.includes('memo:vault/a/消す.md') && x.notice?.includes('削除しました'), { timeout: SLOW_MS + 5000, message: '一覧から消え、削除のお知らせが出る' });
  }

  it('（jade-rs）移している途中に保存しても、元に戻すと、ごみ箱へ移した中身が戻る', () =>
    withApp(small(), async (app) => {
      await deleteWhileEditing(app, async () => {
        await app.setDoc(`${BODY}途中で足した\n`);
        await app.key('Ctrl+S');
        await app.waitFile('a/消す.md', (t) => t.includes('途中で足した'), { timeout: 1500 }).catch(() => {});
      });
      const trashed = trashedText(app);
      await app.click('notice:元に戻す');
      await app.waitFor(() => app.exists('a/消す.md'), { message: '元に戻すと、ファイルが戻る' });
      assert.equal(app.file('a/消す.md'), trashed, '元に戻した中身が、ごみ箱へ移した中身と違う（保存した中身が失われた）');
    }));

  it('（jade-rs）移している途中に自動保存が走っても、元に戻すと、ごみ箱へ移した中身が戻り、消したメモが作り直されない', () =>
    withApp(small({}, { autoSave: true, autoSaveDelay: 0.5 }), async (app) => {
      await deleteWhileEditing(app, async () => {
        await app.setDoc(`${BODY}自動で保存される\n`);
        await app.waitFile('a/消す.md', (t) => t.includes('自動で保存される'), { timeout: 1500 }).catch(() => {});
      });
      await new Promise((r) => setTimeout(r, 1500));
      assert.ok(!app.exists('a/消す.md'), '消したメモが作り直された');
      const trashed = trashedText(app);
      await app.click('notice:元に戻す');
      await app.waitFor(() => app.exists('a/消す.md'), { message: '元に戻すと、ファイルが戻る' });
      assert.equal(app.file('a/消す.md'), trashed, '元に戻した中身が、ごみ箱へ移した中身と違う（保存した中身が失われた）');
    }));

  it('（jade-rs）ごみ箱へ移せなかったら、メモは開いたままで、編集して保存できる', () =>
    withApp(small({ JADE_E2E_FAIL_TRASH: '1' }), async (app) => {
      await app.openMemo('消す', 'vault/a/消す.md');
      await app.rightClick('row:memo:vault/a/消す.md');
      await app.click('menu:メモを削除');
      await app.waitFor((s) => /削除できませんでした/.test(s.notice ?? ''), { timeout: SLOW_MS + 5000, message: '削除できなかったお知らせ' });
      await app.waitFor((s) => s.doc?.file === 'vault/a/消す.md' && !s.doc.locked, { message: 'メモが開いていて、編集できる' });
      await app.setDoc(`${BODY}直した\n`);
      await app.key('Ctrl+S');
      await app.waitFile('a/消す.md', (t) => t.includes('直した'), { timeout: 5000 });
    }));

  it('（jade-rs）移している途中に窓の × を押しても、移し終わるまで終わらない', () =>
    withApp(small(), async (app) => {
      await app.rightClick('row:memo:vault/a/消す.md');
      await app.click('menu:メモを削除');
      await app.send('close').catch(() => {});
      await new Promise((r) => setTimeout(r, 500));
      assert.equal(app.exited, null, '移している途中に終わった（ファイルがごみ箱へ移らないまま残る）');
      await app.waitFor((s) => !s.rows.includes('memo:vault/a/消す.md'), { timeout: SLOW_MS + 5000, message: '一覧から消える' });
      assert.deepEqual(app.trashed(), ['消す.md']);
    }));

  it('（jade-rs）フォルダを、移し終わる前にもう一度消しても、1 回だけ消え、失敗のお知らせが出ない', () =>
    withApp(small(), async (app) => {
      for (let i = 0; i < 2; i++) {
        await app.rightClick('row:dir:vault/b');
        await app.click('menu:フォルダを削除');
        await app.answer('削除する');
      }
      await app.waitFor((s) => !s.rows.includes('dir:vault/b'), { timeout: SLOW_MS + 5000, message: '一覧から消える' });
      await new Promise((r) => setTimeout(r, 500));
      const s = await app.state();
      assert.doesNotMatch(s.notice ?? '', /できませんでした/);
      assert.deepEqual(app.trashed(), ['b']);
    }));
});

// ごみ箱へ移せなかったとき、消そうとする前と同じに戻る（タブ・本文・未保存の印・ペイン・タブの位置。R116 の追いレビュー）
describe('ごみ箱へ移せなかったら、消そうとする前と同じに戻る', () => {
  const BODY = '# 消す\n消すメモ\n';
  const DIRTY = `${BODY}保存していない追記\n`;
  const failing = (prefs = null) => ({
    files: { 'a/消す.md': BODY, 'a/残す.md': '# 残す\n', 'a/三つ目.md': '# 三つ目\n', 'b/中.md': '# 中\n' },
    env: { JADE_E2E_FAIL_TRASH: '1', JADE_E2E_SLOW_TRASH_MS: '500' },
    ...(prefs ? { prefs } : {}),
  });
  // 両方のペインのタブ（ファイル・未保存・選択）と、操作中のペイン
  const snapshot = (s) => ({
    tabs: s.tabs.map((t) => ({ file: t.file, dirty: t.dirty, pinned: t.pinned, active: t.active })),
    other: s.other_tabs ?? null,
    left: s.active_left,
    doc: s.doc ? { file: s.doc.file, text: s.doc.text, dirty: s.doc.dirty } : null,
  });
  // ふつうのタブとして開く（Ctrl+P で開くと、仮開きのタブが入れ替わる）
  const open = async (app, file) => {
    await app.area('core', 'open', { file });
    await app.waitFor((s) => s.doc?.file === file, { message: `「${file}」が開く` });
  };
  const failed = (app) => app.waitFor((s) => /できませんでした/.test(s.notice ?? '') && !s.ask, { timeout: 8000, message: '削除できなかったお知らせ' });

  it('（jade-rs）未保存のメモを消して移せなかったら、未保存の本文のまま、同じタブに戻る', () =>
    withApp(failing(), async (app) => {
      await open(app, 'vault/a/残す.md');
      await open(app, 'vault/a/消す.md');
      await open(app, 'vault/a/三つ目.md');
      await open(app, 'vault/a/消す.md');
      await app.setDoc(DIRTY);
      await app.waitFor((s) => s.doc?.dirty, { message: '未保存になる' });
      const before = snapshot(await app.state());
      await app.rightClick('row:memo:vault/a/消す.md');
      await app.click('menu:メモを削除');
      await app.answer('削除する');
      await failed(app);
      const after = await app.waitFor((s) => s.doc?.file === 'vault/a/消す.md', { message: '消そうとしたメモが開いている' });
      assert.deepEqual(snapshot(after), before);
      assert.equal(app.file('a/消す.md'), BODY);
    }));

  it('（jade-rs）自動保存がオンでも、未保存のメモを消して移せなかったら、未保存の本文が戻り、後で自動保存される', () =>
    withApp(failing({ autoSave: true, autoSaveDelay: 3 }), async (app) => {
      await open(app, 'vault/a/消す.md');
      await app.setDoc(DIRTY);
      await app.rightClick('row:memo:vault/a/消す.md');
      await app.click('menu:メモを削除');
      await app.answer('削除する');
      await failed(app);
      await app.waitFor((s) => s.doc?.file === 'vault/a/消す.md' && s.doc.text === DIRTY, { message: '未保存の本文のまま開いている' });
      await app.waitFile('a/消す.md', (t) => t === DIRTY, { timeout: 8000 });
    }));

  it('（jade-rs）未保存のメモがあるフォルダを消して移せなかったら、タブと未保存の本文が戻る', () =>
    withApp(failing(), async (app) => {
      await open(app, 'vault/a/残す.md');
      await open(app, 'vault/b/中.md');
      await app.setDoc('# 中\n保存していない\n');
      await app.waitFor((s) => s.doc?.dirty, { message: '未保存になる' });
      const before = snapshot(await app.state());
      await app.rightClick('row:dir:vault/b');
      await app.click('menu:フォルダを削除');
      await app.answer('削除する');
      await failed(app);
      const after = await app.waitFor((s) => s.doc?.file === 'vault/b/中.md', { message: '中のメモが開いている' });
      assert.deepEqual(snapshot(after), before);
    }));

  it('（jade-rs）分割した右のペインのメモを消して移せなかったら、同じペインの同じ位置に戻る', () =>
    withApp(failing(), async (app) => {
      await open(app, 'vault/a/残す.md');
      await open(app, 'vault/a/消す.md');
      await app.key('Ctrl+\\');
      await app.waitFor((s) => s.other_tabs && !s.active_left, { message: '右に分かれる' });
      await open(app, 'vault/a/三つ目.md');
      await app.waitFor((s) => s.tabs.length === 2, { message: '右のペインにタブが 2 つ' });
      const before = snapshot(await app.state());
      await app.rightClick('row:memo:vault/a/消す.md');
      await app.click('menu:メモを削除');
      await failed(app);
      await new Promise((r) => setTimeout(r, 300));
      assert.deepEqual(snapshot(await app.state()), before);
    }));

  // 組み合わせを動かして見つけた（直す途中の版で落ちた）: 分割の、操作していない側のペインのただ 1 つのタブ
  it('（jade-rs）操作していない側のペインのただ 1 つのタブを消して移せなかったら、分割ごと元に戻る', () =>
    withApp(failing(), async (app) => {
      await open(app, 'vault/a/残す.md');
      await open(app, 'vault/a/消す.md');
      await app.key('Ctrl+' + String.fromCharCode(92));
      await app.waitFor((s) => s.other_tabs && !s.active_left, { message: '右に分かれる' });
      await app.key('Ctrl+Alt+Left');
      await app.waitFor((s) => s.active_left, { message: '左のペインを操作する' });
      const before = snapshot(await app.state());
      await app.rightClick('row:memo:vault/a/消す.md');
      await app.click('menu:メモを削除');
      await failed(app);
      await new Promise((r) => setTimeout(r, 300));
      assert.deepEqual(snapshot(await app.state()), before);
    }));
});
