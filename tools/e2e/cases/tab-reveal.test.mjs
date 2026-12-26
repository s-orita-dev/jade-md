// 選んだタブが帯の外に隠れているとき、見える所へ流す（R161。Electron 版にも無い動き。Electron 版より良くする）。
//   タブを選んだとき・開いたときだけ、帯を必要な分だけ流す（運んでいる途中は流さない）
import assert from 'node:assert/strict';
import { describe, it, withApp } from '../lib.mjs';

const N = 25;
const files = Object.fromEntries(Array.from({ length: N }, (_, i) => [`長めの名前のメモ ${String(i).padStart(2, '0')}.md`, `# メモ ${i}\n`]));
const fileOf = (i) => `vault/長めの名前のメモ ${String(i).padStart(2, '0')}.md`;

// タブ i が、帯の中に欠けずに見えているか（見えている枠の幅が、タブの幅と同じ。帯の外にはみ出した分は見えない）
async function shownInStrip(app, i) {
  const tab = await app.bounds(`#tab-l-${i}`);
  if (!tab?.visible) return false;
  return Math.abs(tab.visible[2] - tab.bounds[2]) <= 1;
}

describe('選んだタブを、帯の見える所へ流す', () => {
  it('（jade-rs）タブを帯からあふれるほど開くと、開いたタブが見え、Ctrl+1 で最初のタブへ移ると最初のタブが見える', () =>
    withApp({ files, prefs: { previewTabs: false } }, async (app) => {
      await app.resize(900, 600);
      for (let i = 0; i < N; i++) await app.area('core', 'open', { file: fileOf(i) });
      await app.waitFor((s) => s.tabs.length === N && s.doc?.file === fileOf(N - 1), { message: `${N} 個のタブ` });
      await app.send('frame');
      await app.send('frame');
      // 前提: 帯からあふれている（全部のタブの幅の和が、帯より広い）
      const strip = await app.bounds('#tab-strip-l');
      const first = await app.bounds('#tab-l-0');
      assert.ok(first.bounds[2] * N > strip.bounds[2], '前提: タブが帯からあふれていない');
      assert.ok(await shownInStrip(app, N - 1), '開いた最後のタブが、帯の外に隠れている');
      await app.key('Ctrl+1');
      await app.waitFor((s) => s.doc?.file === fileOf(0), { message: '最初のタブへ移る' });
      await app.send('frame');
      await app.send('frame');
      assert.ok(await shownInStrip(app, 0), 'Ctrl+1 で選んだ最初のタブが、帯の外に隠れている');
    }));

  // 右端で欠けたタブを押すと、帯が流れてタブが左へ動く。同じ所を続けて押すと、2 回目が閉じるボタンに当たり、
  //   ダブルクリックしただけのタブが閉じた（無作為の操作の確かめで見つけた。種 1226 の 343 手目。2026-12-26）
  it('（jade-rs）右端で欠けたタブをダブルクリックしても閉じない。閉じるボタンの連打では、続けて閉じる', () =>
    withApp({ files, prefs: { previewTabs: false } }, async (app) => {
      await app.resize(900, 600);
      for (let i = 0; i < N; i++) await app.area('core', 'open', { file: fileOf(i) });
      await app.waitFor((s) => s.tabs.length === N, { message: `${N} 個のタブ` });
      await app.key('Ctrl+1');
      await app.waitFor((s) => s.doc?.file === fileOf(0), { message: '最初のタブへ移る' });
      await app.send('frame');
      await app.send('frame');
      // 実物のマウスと同じに、続けて押した回数を数えて送る
      const press = async (x, y, clicks) => {
        await app.mouse('down', x, y, { clicks });
        await app.mouse('up', x, y, { clicks });
        await app.send('frame');
        await app.send('frame');
      };
      let k = 0;
      while (await shownInStrip(app, k)) k++;
      const tab = await app.bounds(`#tab-l-${k}`);
      const close = await app.bounds(`#tab-close-l-${k}`);
      assert.ok(tab?.visible && close, `前提: 右端で欠けたタブが無い（${k}）`);
      // タブが流れた後に、閉じるボタンの真ん中が来る所
      const shift = tab.bounds[2] - tab.visible[2];
      const x = close.bounds[0] + close.bounds[2] / 2 - shift;
      const y = close.bounds[1] + close.bounds[3] / 2;
      assert.ok(x > tab.visible[0] && x < tab.visible[0] + tab.visible[2], '前提: 押す所が、欠けたタブの見えている所に無い');
      await press(x, y, 1);
      assert.equal((await app.state()).doc?.file, fileOf(k), '1 回目でタブが選ばれない');
      const moved = await app.bounds(`#tab-close-l-${k}`);
      assert.ok(Math.abs(moved.bounds[0] + moved.bounds[2] / 2 - x) <= 2, '前提: 閉じるボタンが、押した所へ来ていない');
      await press(x, y, 2);
      await press(x, y, 3);
      assert.equal((await app.state()).tabs.length, N, 'ダブルクリックしたタブが閉じた');
      // 閉じるボタンを狙って押せば、1 回で閉じる。続けて押せば、次のタブも閉じる
      await press(x, y, 1);
      assert.equal((await app.state()).tabs.length, N - 1, '閉じるボタンで閉じない');
      const next = (await app.elements('tab-close-l-')).find((e) => e.visible);
      const [cx, cy] = [next.visible[0] + next.visible[2] / 2, next.visible[1] + next.visible[3] / 2];
      await press(cx, cy, 1);
      await press(cx, cy, 2);
      assert.equal((await app.state()).tabs.length, N - 3, '閉じるボタンの連打で、続けて閉じない');
    }));

  // 段がタブ 1 枚より狭いと、タブの右端に合わせて流れ、見えるのが閉じるボタンだけになった。タブを選ぶつもりで押すと閉じた
  //   （無作為の操作の確かめで見つけた。種 1226 の 1740 手目。2026-12-26）
  it('（jade-rs）段がタブより狭いときは、タブの左の端（題）を見せる', () =>
    withApp({ files }, async (app) => {
      await app.area('core', 'open', { file: fileOf(0) });
      await app.waitFor((s) => s.doc?.file === fileOf(0), { message: 'メモを開く' });
      await app.key('Ctrl+\\');
      await app.waitFor((s) => Array.isArray(s.other_tabs), { message: '分割になりません（前提）' });
      await app.area('core', 'open', { file: fileOf(1) });
      await app.waitFor((s) => s.doc?.file === fileOf(1), { message: '右の段で開く' });
      // 段が狭くなる幅を順に試す（窓を狭めたときと、狭い窓で開き直したときの両方の流し方を通る）
      let narrow = 0;
      for (const w of [860, 820, 800, 600, 560, 500]) {
        await app.resize(w, 800);
        for (let i = 0; i < 4; i++) await app.send('frame');
        for (const side of ['l', 'r']) {
          const tab = await app.bounds(`#tab-${side}-0`);
          const strip = await app.bounds(`#tab-strip-${side}`);
          if (!tab || strip.bounds[2] < 1 || tab.bounds[2] <= strip.bounds[2] + 1) continue;
          narrow++;
          const gap = tab.bounds[0] - strip.bounds[0];
          assert.ok(Math.abs(gap) <= 1, `幅 ${w}・${side}: タブの左の端が段の左の端に無い（${gap}px）`);
        }
      }
      assert.ok(narrow > 0, '前提: 段より広いタブが無い');
    }));

  // R185: 選んだタブを見える所へ流すのは、選んだとき・開いたときだけだった。窓を狭めて帯が狭くなると、選んだタブが帯の外に残った
  //   （試作のアプリバー無しの窓で、狭い幅の左のペインの選んだタブが帯の外に出ていたのを、親の見立てで見つけた。2026-12-02）
  it('（jade-rs）窓を狭めて帯が狭くなっても、選んでいるタブは帯の見える所にある', () =>
    withApp({ files, prefs: { previewTabs: false } }, async (app) => {
      await app.resize(1600, 600);
      for (let i = 0; i < N; i++) await app.area('core', 'open', { file: fileOf(i) });
      await app.waitFor((s) => s.tabs.length === N, { message: `${N} 個のタブ` });
      await app.key('Ctrl+1');
      await app.waitFor((s) => s.doc?.file === fileOf(0), { message: '最初のタブへ移る' });
      await app.send('frame');
      await app.send('frame');
      // 広い帯で欠けずに見えている、いちばん右のタブを選ぶ
      let k = 0;
      while (k + 1 < N && (await shownInStrip(app, k + 1))) k++;
      assert.ok(k >= 3, `前提: 広い帯に 4 つ以上のタブが見えていない（${k + 1}）`);
      await app.click(`#tab-l-${k}`);
      await app.waitFor((s) => s.doc?.file === fileOf(k), { message: `タブ ${k} を選ぶ` });
      await app.send('frame');
      assert.ok(await shownInStrip(app, k), `前提: 選んだタブ ${k} が見えていない`);
      // 窓を狭める。選んだタブは、狭い帯では右の外に出る位置にある
      for (const w of [1000, 760]) {
        await app.resize(w, 600);
        await app.send('frame');
        await app.send('frame');
        await app.send('frame');
        assert.ok(await shownInStrip(app, k), `幅 ${w}: 選んでいるタブ ${k} が、帯の外に隠れている`);
      }
    }));

  // R185 の続き（レビューの細かい指摘 2026-12-02）: 幅が変わるたびに選んだタブへ流すと、自分で帯を流して選んだタブを外へ出した後、
  //   窓を 1px 狭める・広げる・サイドバーを閉じる、のどれでも選んだタブへ戻された。流し直すのは「幅が変わる前は見えていて、
  //   幅の変化で見えなくなった」ときだけにする
  it('（jade-rs）自分で帯を流して選んだタブを外へ出した後は、窓の幅が変わっても、流した位置のまま', () =>
    withApp({ files, prefs: { previewTabs: false } }, async (app) => {
      await app.resize(1000, 600);
      for (let i = 0; i < N; i++) await app.area('core', 'open', { file: fileOf(i) });
      await app.waitFor((s) => s.tabs.length === N, { message: `${N} 個のタブ` });
      await app.key('Ctrl+1');
      await app.waitFor((s) => s.doc?.file === fileOf(0), { message: '最初のタブへ移る' });
      await app.send('frame');
      await app.send('frame');
      assert.ok(await shownInStrip(app, 0), '前提: 選んだ最初のタブが見えていない');
      // 帯を自分で流して、選んでいる最初のタブを外へ出す
      await app.scroll('#tab-strip-l', 600);
      await app.send('frame');
      await app.send('frame');
      assert.ok(!(await shownInStrip(app, 0)), '前提: 帯を流しても、最初のタブが外へ出ない');
      for (const [what, act] of [
        ['窓を 1px 狭める', () => app.resize(999, 600)],
        ['窓を広げる', () => app.resize(1200, 600)],
        ['サイドバーを閉じる（帯が広くなる）', () => app.key('Ctrl+Shift+B')],
      ]) {
        await act();
        await app.send('frame');
        await app.send('frame');
        await app.send('frame');
        assert.ok(!(await shownInStrip(app, 0)), `${what}と、自分で流した帯が、選んでいる最初のタブへ戻された`);
      }
    }));
});
