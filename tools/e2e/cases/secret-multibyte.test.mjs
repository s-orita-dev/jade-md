// （jade-rs）値の頭が強調の記号で、尻が多バイトの字の「パスワード: 値」の行で、起動のたびに落ちた（R221。2.11.0）。
//   secrets.rs の secret_value が、前後の同じ記号を外すとき、尻を頭と同じバイト数で切って字の途中を指した。
//   描くたびに呼ばれ、起動のときに前回のタブを戻して描くので、起動し直しても、入れ直しても落ちた。
//   Electron 版は前後に同じ記号が無ければ値の全体を伏せる（renderer/secrets.js 21〜24 行の trimMarks）
//   確かめ方: その行のあるメモを開いて描いても、起動し直してタブが戻っても落ちず（errors.log の panic と終了コードは lib.mjs が見る）、
//   値の字が描いた行に 1 か所も出ない
import assert from 'node:assert/strict';
import { describe, it, before, after, App, X } from '../lib.mjs';

// 伏せる値の、ほかの所に出ない英字の部分（値の全体を伏せるので、この字が描かれていれば伏せていない）
const SECRETS = ['firstsecret', 'secondsecret', 'thirdsecret', 'fourthsecret', 'fifthsecret'];
const MEMO = [
  '先頭の行',
  '',
  'パスワード: *firstsecretあ',
  'token: _secondsecret（メモ）',
  '- api key：**thirdsecret*い',
  '・暗証：`fourthsecret`（仮）',
  'password: ***fifthsecret😀',
  '',
].join('\n');

const drawn = (s) => (s.share.editor?.lines ?? []).map((l) => l.text);

describe('（jade-rs）頭が記号で尻が多バイトの字の秘密の値', () => {
  let app;
  before(async () => {
    app = await App.launch({ files: { '多バイト.md': MEMO } });
  });
  after(() => app?.kill());

  // カーソルを先頭の行に置き、秘密の値の行まで描き終えたら、描いた行を返す
  const drawnWithCursorAtTop = async (message) => {
    await app.select(0);
    const s = await app.waitFor((s) => s.doc?.title === '多バイト' && s.doc.selection[1] === 0 && drawn(s).some((l) => l.includes('password')), {
      message,
    });
    return drawn(s);
  };
  const shown = (lines) => SECRETS.filter((v) => lines.some((l) => l.includes(v)));

  it('（jade-rs）その行のあるメモを開いて描いても落ちず、値を伏せる', async () => {
    await app.openMemo('多バイト');
    assert.deepEqual(shown(await drawnWithCursorAtTop('秘密の値の行が描かれません')), X([], SECRETS));
    assert.equal(app.crashed(), null);
  });

  it('（jade-rs）起動し直して前回のタブが戻っても落ちず、値を伏せたまま', async () => {
    await app.restart();
    assert.deepEqual(shown(await drawnWithCursorAtTop('起動し直した後、戻したタブの秘密の値の行が描かれません')), X([], SECRETS));
    assert.equal(app.crashed(), null);
  });
});
