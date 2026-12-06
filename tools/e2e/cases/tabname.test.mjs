// Electron 版の test/e2e/tabname.test.js を書き起こしたもの。タブの名前（仮開きの斜体・長い名前の「…」）
//   Electron 版は、切り取りを外したときと画素が同じかを撮って比べる。jade-rs は描いた字の枠（app.painted）で見る:
//   字の枠（切り抜く前）と見えている枠が同じなら、その字は切れていない。
import assert from 'node:assert/strict';
import { describe, it, before, after, App, X } from '../lib.mjs';

const TITLES = ['Wordy title', 'サンプル', '別のメモ'];
// 「…」で省くことを確かめる長い名前（Electron 版は名前の欄の text-overflow を見る。jade-rs は実際に長い名前で描いて見る）
// 40 字。タブの幅（280px）には 20 字ほどしか入らないので、「…」を含めても描く字は 40 より少なくなる
const LONG = 'とても長い名前のメモでタブの幅には収まらないもの'.repeat(2).slice(0, 40);

describe('タブの名前', () => {
  let app;
  before(async () => {
    app = await App.launch({ files: Object.fromEntries([...TITLES, LONG].map((t) => [`${t}.md`, `# ${t}\n`])), prefs: { theme: 'light', windowGlass: false } });
    // マウスをタブから離しておく
    await app.mouse('move', 600, 500);
  });
  after(() => app?.kill());

  // 選んでいるタブの名前の字（閉じるボタンの絵より左のもの）
  async function nameGlyphs() {
    const s = await app.state();
    const i = s.tabs.findIndex((t) => t.active);
    const close = await app.target(`#tab-close-l-${i}`);
    const { glyphs } = await app.painted(`#tab-l-${i}`);
    return { tab: s.tabs[i], glyphs: glyphs.filter((g) => g.bounds[0] + g.bounds[2] <= close.x) };
  }
  // 窓枠・ブロック・帳面（帳面は形の設定によらない）。最後は起動のときの形（light・窓枠）に戻す
  const LOOKS = [['block', 'light'], ['block', 'ledger'], ['frame', 'light']];
  async function setLook(shape, theme) {
    await app.area('shape', 'set_shape', { key: shape });
    await app.area('shape', 'set_theme', { key: theme });
    await app.waitFor((s) => s.shape.look.chosen === shape && s.shape.look.theme === theme, { message: `${shape}・${theme} にならない` });
  }
  const cut = (g) => g.visible[2] < g.bounds[2] - 0.01 || g.visible[3] < g.bounds[3] - 0.01;

  for (const title of TITLES) {
    it(
      `仮開きのタブの斜体の名前（${title}）は、最後の文字の右端が切れない`,
      async () => {
        await app.openMemo(title);
        // （jade-rs）タブの見た目は形ごとに違う（窓枠・ブロック・帳面は左に番号の箱）ので、3 つの形で見る
        const cuts = [];
        for (const [shape, theme] of LOOKS) {
          await setLook(shape, theme);
          const { tab, glyphs } = await nameGlyphs();
          assert.equal(tab.preview, true, '仮開きのタブになっていません');
          assert.ok(glyphs.length > 0, `${shape}・${theme}: 名前の字が描かれていません`);
          const n = glyphs.filter(cut).length;
          if (n > 0) cuts.push(`${shape}・${theme} で ${n} 字`);
        }
        assert.deepEqual(cuts, X([], ['切れていないはずの字']), `名前の右端が切り取られています（一部が見えない字: ${cuts.join('、')}）`);
      },
    );
  }

  it('長い名前は、これまでどおり「…」で省く（切り取りの設定は残す）', async () => {
    await app.openMemo(LONG);
    const { glyphs } = await nameGlyphs();
    // 省いていれば、描いた字は名前より少なく（「…」を含む）、どの字も途中で切れていない
    assert.ok(glyphs.length < X(LONG.length, 0), `名前を省いていない（${glyphs.length} 字を描いた）`);
    assert.deepEqual(glyphs.filter(cut), [], '字が途中で切れている（「…」で省かずに切り取った）');
  });
});
