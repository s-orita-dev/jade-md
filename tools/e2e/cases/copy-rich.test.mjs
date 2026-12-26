// （jade-rs）書式付きでコピー（Ctrl+Alt+C・右クリック・コマンドパレット。app/copy_rich.rs、rich_copy.rs）。Electron 版には無い機能。
//   HTML は、E2E のクリップボードの文字に添えたもの（状態の clipboard_html）で見る。OS のクリップボードには触らない
import assert from 'node:assert/strict';
import { describe, it, before, after, App, X } from '../lib.mjs';

const TABLE = '| 名前 | 数 |\n| --- | --: |\n| a | 1 |\n| b | 2 |';
const PNG = 'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==';
const MEMO = `# 手順\n\n- [x] 済み\n\n${TABLE}\n\n![](images/点.png)\n`;
const SECRET = '# 接続\n\nパスワード: hunter2\n';
const FLOW = '# 図\n\n```mermaid\ngraph TD\n  A[はじめ] --> B[おわり]\n```\n';

describe('書式付きでコピー', () => {
  let app;
  before(async () => {
    app = await App.launch({
      files: { '手順.md': MEMO, '接続.md': SECRET, '図.md': FLOW, 'images/点.png': Buffer.from(PNG, 'base64') },
    });
  });
  after(() => app?.kill());

  // 前の中身と取り違えないように、印を入れてから操作し、印が替わるのを待つ
  async function copied(act, timeout = 5000) {
    await app.setClipboard('前の中身');
    await act();
    const s = await app.waitFor((st) => st.clipboard !== '前の中身', { timeout, message: 'コピーされません' });
    return { text: s.clipboard, html: s.clipboard_html };
  }
  const press = () => app.key('Ctrl+Alt+C');

  it('（jade-rs）選択が無ければ、メモ全体を文字と HTML の両方で入れる', async () => {
    await app.openMemo('手順');
    await app.select(0);
    const { text, html } = await copied(press);
    assert.equal(text, X(MEMO, ''), '文字は Markdown のまま');
    for (const part of ['<h1>手順</h1>', '☑ ', '<table border="1"', '<img src="data:image/png;base64,']) {
      assert.ok(X(html.includes(part), !html.includes(part)), `HTML に ${part} がありません: ${html.slice(0, 600)}`);
    }
  });

  it('（jade-rs）表の途中から選ぶと、文字は選んだまま、HTML には見出しの行も入る', async () => {
    const from = MEMO.indexOf('b | 2');
    await app.select(from, from + 5);
    const { text, html } = await copied(press);
    assert.equal(text, X('b | 2', ''));
    assert.ok(html.includes('>名前</th>') && html.includes('>b</td>') && !html.includes('>a</td>'), html);
  });

  it('（jade-rs）Ctrl+C は、今までどおり文字だけ', async () => {
    await app.select(0, 4);
    const { text, html } = await copied(() => app.key('Ctrl+C'));
    assert.equal(text, X('# 手順', ''));
    assert.equal(html, null);
  });

  it('（jade-rs）コマンドパレットからもコピーできる', async () => {
    await app.select(0, 4);
    const { html } = await copied(() => app.command('書式付きでコピー'));
    assert.ok(X(html.includes('<h1>手順</h1>'), false), html);
  });

  it('（jade-rs）右クリックの「書式付きでコピー」でもコピーできる', async () => {
    await app.select(0, 4);
    const { html } = await copied(async () => {
      const { x, y } = await app.charCenter(3);
      await app.clickAt(x, y, { button: 'right' });
      const { editing } = await app.waitFor((s) => s.editing?.menu, { message: '右クリックのメニューが出ません' });
      await app.click(`#ctx-item-0-${editing.menu.indexOf('書式付きでコピー')}`);
    });
    assert.ok(X(html.includes('<h1>手順</h1>'), false), html);
  });

  it('（jade-rs）パスワードがあっても、聞かずにそのままコピーする', async () => {
    await app.openMemo('接続');
    await app.select(0);
    const { text, html } = await copied(press);
    assert.equal(text, X(SECRET, ''));
    assert.ok(X(html.includes('パスワード: hunter2'), false), html);
  });

  it('（jade-rs）Mermaid の図は PNG の画像になる', async () => {
    await app.openMemo('図');
    await app.select(0);
    const { html } = await copied(press, 30_000);
    assert.ok(X(html.includes('<img src="data:image/png;base64,'), false), html.slice(0, 600));
    assert.ok(!html.includes('graph TD'), '図の書き方が残っています');
  });
});
