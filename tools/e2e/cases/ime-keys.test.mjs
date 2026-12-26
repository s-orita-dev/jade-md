// （jade-rs）文字にならないキー（変換・無変換・半角/全角など）も、OS（IME）へ渡す。
//   https://github.com/s-orita-dev/jade-md/issues/1 : 半/全・変換・無変換キーが効かない。
//   GPUI の窓の手続きは、文字にも名前のあるキーにもならないキーを、TranslateMessage を呼ばずに捨てていた。
//   IME は TranslateMessage から先でキーを受け取るので、捨てると IME の切り替え・変換が動かない
import assert from 'node:assert/strict';
import { describe, it, before, after, App, X } from '../lib.mjs';

const IME_KEYS = [
  ['変換', 0x1c, 0x79],
  ['無変換', 0x1d, 0x7b],
  ['半角/全角（F3）', 0xf3, 0x29],
  ['半角/全角（F4）', 0xf4, 0x29],
  ['カタカナ/ひらがな', 0xf2, 0x70],
  ['IME オン', 0x16, 0],
  ['IME オフ', 0x1a, 0],
];
const VK_S = 0x53;

describe('（jade-rs）IME のキーを OS へ渡す', () => {
  let app;
  before(async () => {
    app = await App.launch({ files: { 'メモ.md': '本文\n' } });
    await app.openMemo('メモ');
  });
  after(() => app?.kill());

  const translated = async () => (await app.state()).translated_keys;

  for (const [name, vk, scan] of IME_KEYS) {
    it(`（jade-rs）${name}キーは、1 回押すと 1 回だけ IME へ渡り、本文は変わらない`, async () => {
      const before = (await translated()).length;
      const text = await app.doc();
      // 後から押した S の知らせが届いていれば、前のキーの知らせも処理が済んでいる
      await app.send('wmkey', { vk, scan });
      await app.send('wmkey', { vk: VK_S, scan: 0x1f });
      await app.waitFor((s) => s.translated_keys.slice(before).includes(VK_S), { message: 'S が届かない' });
      assert.deepEqual((await translated()).slice(before), X([vk, VK_S], [VK_S]));
      await app.waitFor((s) => s.doc.text !== text, { message: 'S が本文に入らない' });
      await app.key('Backspace');
      assert.equal(await app.doc(), text);
    });
  }
});
