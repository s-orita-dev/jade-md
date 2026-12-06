// 画面の状態（ui-state.json）を書く間、画面が止まらない（R162）。外のアプリでの書き換えの取り込み・メモを開く・サイドバー・
//   字の大きさなど、多くの操作のたびに画面の状態を書く。前は画面のスレッドで書いていたので、ディスクが混むと、その間画面が
//   止まった（関門の種で、外の書き換え 282ms。tools/perf/disk-stall.mjs で、ディスクを 300ms 遅く見せかけると 300ms 止まる）。
//   止まりの上限は、削除（delete-stall.test.mjs）と同じ 100ms を 3 回の一番短いもので
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { describe, it, withApp } from '../lib.mjs';

const LIMIT_MS = 100;
const TRIES = 3;
const LONG = `${Array.from({ length: 150 }, (_, i) => `行 ${i} の本文`).join('\n')}\n`;
const files = { '長い控え.md': `# 長い控え\n${LONG}`, 'ほか.md': '# ほか\n' };
const opts = { files, env: { JADE_E2E_SLOW_DISK_MS: '300' } };

async function shortest(app, what, fn) {
  const all = [];
  for (let i = 0; i < TRIES; i++) {
    await new Promise((r) => setTimeout(r, 500));
    await app.stall();
    await fn(i);
    await new Promise((r) => setTimeout(r, 700));
    all.push(await app.stall());
  }
  assert.ok(Math.min(...all) < LIMIT_MS, `${what}で、画面が ${all.map((x) => x.toFixed(0)).join('・')}ms 止まった（${TRIES} 回の一番短いものの上限 ${LIMIT_MS}ms）`);
}

describe('画面の状態を書く間、画面が止まらない', () => {
  it('（jade-rs）開いている長いメモを、外のアプリで書き換えて取り込んでも、画面が止まらない', () =>
    withApp(opts, async (app) => {
      await app.area('core', 'open', { file: 'vault/長い控え.md' });
      await shortest(app, '外のアプリでの書き換えの取り込み', async (i) => {
        const text = `# 長い控え\n外で書き換え ${i}\n${LONG}`;
        app.write('長い控え.md', text);
        await app.waitFor((s) => s.doc?.text === `外で書き換え ${i}\n${LONG}` || s.doc?.text?.startsWith(`# 長い控え\n外で書き換え ${i}`), { timeout: 10000, message: '書き換えを取り込む' });
      });
    }));

  it('（jade-rs）サイドバーを閉じる・開くと、画面の状態は書かれるが、画面は止まらない', () =>
    withApp(opts, async (app) => {
      await shortest(app, 'サイドバーの開け閉め', () => app.key('Ctrl+Shift+B'));
      // 書くのを待たずに進めても、画面の状態は、終わる前に書き終える
      const path = join(app.appData, 'jade-gpui', 'ui-state.json');
      await app.close({ keep: true });
      const saved = JSON.parse(readFileSync(path, 'utf8'));
      assert.equal(saved.showSidebar ?? saved.show_sidebar, false, '最後のサイドバーの状態（閉じた）が、ui-state.json に書かれていない');
    }));

  // 下書き（未保存の本文）は、打つのを止めて 300ms 後に画面の状態に入れて書く（app/drafts.rs の DRAFT_DELAY）。裏で書くようにして、
  //   ほかの書き込みの途中なら、その後に書く。画面の状態はどの書き込みも今の下書きを入れるので、打った後に始まった書き込みは
  //   それだけで下書きを届ける。遅らせうるのは打つ前に始まった書き込みだけで、届くのは遅くとも 300 + 書く時間 × 2 の手前
  //   （ディスク 300ms で測って 577〜599ms。画面のスレッドで書いていた前も 300 + 書く時間で、約 600ms）。
  //   落ちた・電源が切れたときに失う本文が増えすぎないよう、ディスクが 300ms 遅くても、打つのを止めて 1 秒以内に届くことを上限にする
  it('（jade-rs）打つのを止めて 1 秒以内に、下書きがディスクに届く（ディスクが遅く、ほかの画面の状態を書いている途中でも）', () =>
    withApp(opts, async (app) => {
      const DRAFT_LIMIT_MS = 1000;
      await app.area('core', 'open', { file: 'vault/ほか.md' });
      await app.select((await app.doc()).length);
      const path = join(app.appData, 'jade-gpui', 'ui-state.json');
      const has = (word) => {
        try {
          return JSON.parse(readFileSync(path, 'utf8')).drafts?.some((d) => String(d.body).includes(word));
        } catch {
          return false; // 置き換えの途中は読めないことがある
        }
      };
      const all = [];
      for (let i = 0; i < TRIES; i++) {
        const word = `下書き${i}`;
        await app.type(word);
        const t0 = Date.now();
        // 下書きを頼む（300ms 後）直前に、ほかの画面の状態の書き込み（サイドバー）を始めておく
        await new Promise((r) => setTimeout(r, 250));
        await app.key('Ctrl+Shift+B');
        let ms = null;
        while (Date.now() - t0 < 5000) {
          if (has(word)) {
            ms = Date.now() - t0;
            break;
          }
          await new Promise((r) => setTimeout(r, 10));
        }
        assert.ok(ms !== null, `下書き「${word}」が 5 秒たっても ui-state.json に書かれない`);
        all.push(ms);
      }
      assert.ok(Math.max(...all) < DRAFT_LIMIT_MS, `打つのを止めてから下書きが届くまで ${all.join('・')}ms（上限 ${DRAFT_LIMIT_MS}ms）`);
    }));

  // 2 人目のレビュー（cm6-parity）の細かい 2: 裏のスレッドが、画面のスレッドも取る鍵（PENDING）を持ったまま置き換え（rename）を
  //   していた。置き換えが遅いと、続けて画面の状態を頼んだ画面のスレッド（save_in_background）が、その間待たされた
  it('（jade-rs）画面の状態の置き換えが遅くても、続けて画面の状態を頼む画面のスレッドは止まらない', () =>
    withApp({ files, env: { JADE_E2E_SLOW_UI_STATE_RENAME_MS: '1000' } }, async (app) => {
      await shortest(app, '置き換えの遅い間のサイドバーの開け閉め', async () => {
        await app.key('Ctrl+Shift+B');
        await new Promise((r) => setTimeout(r, 150));
        await app.key('Ctrl+Shift+B');
      });
    }));

  // 2 人目のレビュー（cm6-parity）の細かい 1: 終えるときの画面の状態の書き込みを、上限無しで画面のスレッドで待っていた。
  //   %APPDATA% がつながりの切れたネットワークの上にあると、応答なしのまま終われなかった。上限（ふだんは 60 秒。E2E は
  //   JADE_E2E_EXIT_WRITE_LIMIT_MS で縮める）で切って終わり、記録に 1 行残す（ファイルの名前だけ。絶対パスは入れない）
  it('（jade-rs）終えるときの画面の状態の書き込みが上限を越えて遅くても、上限で終わり、記録に残す', () =>
    withApp({ files, env: { JADE_E2E_SLOW_UI_STATE_MS: '20000', JADE_E2E_EXIT_WRITE_LIMIT_MS: '2000' } }, async (app) => {
      await app.area('core', 'open', { file: 'vault/ほか.md' });
      await app.setDoc('# ほか\n書きかけ\n', 0);
      const t0 = Date.now();
      await app.close({ keep: true, timeout: 60_000 });
      const ms = Date.now() - t0;
      assert.ok(ms < 12_000, `終えるのに ${ms}ms かかった（上限 2000ms で切って終わるはず）`);
      const lines = readFileSync(join(app.appData, 'jade-gpui', 'logs', 'errors.log'), 'utf8')
        .trim()
        .split('\n')
        .map((l) => JSON.parse(l).message ?? '');
      const hit = lines.find((m) => m.includes('ui-state.json'));
      assert.ok(hit, `記録に、画面の状態を書き終えられなかった行が無い: ${JSON.stringify(lines)}`);
      assert.ok(!/[A-Za-z]:\\/.test(hit), `記録に絶対パスが入った: ${hit}`);
    }));
});
