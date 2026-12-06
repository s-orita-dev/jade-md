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
