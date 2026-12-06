// （jade-rs）Light・Dark の地の見直しと、強調の色（設定の accentColor）。Electron 版に無い（2026-12-01 のユーザーの決め）。
//   Light の地は紙・石・墨の色へ半分寄せ、Dark の地は青みの灰（Slate）にする（apps/jade-gpui/themes/overrides.css）。
//   強調の色は、翡翠（既定）・Indigo・Sky・Coral・Sage から、設定 → 外観で選ぶ（accents.css）。選べるのは Light・Dark だけ
import assert from 'node:assert/strict';
import { describe, it, before, after, App } from '../lib.mjs';

const box = (v) => ({ x: v[0], y: v[1], w: v[2], h: v[3] });
const targetsOf = (s, prefix) => Object.entries(s.targets).filter(([k]) => k.startsWith(prefix)).map(([k, v]) => [k, box(v)]);
async function openLook(app) {
  const s = await app.state();
  if (!s.settings) await app.key('Ctrl+,');
  await app.waitFor((s) => s.settings, { message: '設定画面が開きません' });
  await app.click('#set-page-0');
  await app.waitFor((s) => s.settings === '外観', { message: '外観のページになりません' });
}
// 選択欄を見える所まで送ってから押す（設定の画面は送れる）
async function press(app, name, scroller = '#set-body') {
  for (let i = 0; i < 40; i++) {
    const body = await app.target(scroller);
    const v = (await app.state()).targets[name];
    if (!v) throw new Error(`${name} がありません`);
    const b = box(v);
    if (b.y >= body.y - 1 && b.y + b.h <= body.y + body.h + 1) return app.click(name);
    await app.scroll(scroller, Math.sign(b.y - body.y) * Math.min(Math.abs(b.y - body.y), body.h * 0.5));
  }
  throw new Error(`${name} を見える所まで送れません`);
}
async function choose(app, key, label) {
  const s = await app.waitFor((s) => targetsOf(s, `select:${key}:`).length, { message: `選択欄 ${key} がありません` });
  await press(app, targetsOf(s, `select:${key}:`)[0][0]);
  await app.waitFor((s) => s.targets[`choice:${key}:${label}`], { message: `選択欄 ${key} に「${label}」がありません` });
  await press(app, `choice:${key}:${label}`, '#set-select-list');
  await app.waitFor((s) => s.targets[`select:${key}:${label}`], { message: `選択欄 ${key} が「${label}」になりません` });
}
const colors = async (app) => (await app.state()).shape.look_.colors;
const prefs = (app) => app.appFile('ui-state.json')?.prefs ?? {};

describe('（jade-rs）Light・Dark の地の見直し', () => {
  it('（jade-rs）Light の地は紙の色へ半分寄せた #f9f8f6、Dark の地は Slate の #373b41', async () => {
    const got = {};
    for (const theme of ['light', 'dark']) {
      const app = await App.launch({ prefs: { theme, windowGlass: false } });
      got[theme] = (await colors(app)).bg;
      app.kill();
    }
    assert.deepEqual(got, { light: '#f9f8f6ff', dark: '#373b41ff' });
  });
});

describe('（jade-rs）強調の色を、設定 → 外観で選ぶ', () => {
  let app;
  before(async () => {
    app = await App.launch({ prefs: { theme: 'light', windowGlass: false } });
  });
  after(() => app?.kill());

  it('（jade-rs）既定は翡翠（今の Light の強調色のまま）', async () => {
    await openLook(app);
    assert.ok((await app.state()).targets['select:accent:翡翠（既定）'], '強調の色の欄が「翡翠（既定）」でない');
    assert.equal((await colors(app)).accent, '#23876aff');
  });

  it('（jade-rs）Indigo を選ぶと、強調色が Indigo の 600 になり、設定に accentColor で残る', async () => {
    await openLook(app);
    await choose(app, 'accent', 'Indigo');
    await app.waitFor(() => prefs(app).accentColor === 'indigo', { message: '設定に accentColor が残らない' });
    assert.equal((await colors(app)).accent, '#3a4fd1ff');
    await app.key('Escape');
  });

  // （2026-12-01 まで Jade で確かめていた。Jade を出さなくなったので、色の決まっている Solarized Osaka で確かめる）
  it('（jade-rs）Solarized Osaka の間は選べず、Solarized Osaka の強調色のまま。選んでいた色は覚えたまま', async () => {
    await app.area('shape', 'set_theme', { key: 'solarized-osaka' });
    await app.waitFor((s) => s.shape.look.theme === 'solarized-osaka', { message: 'solarized-osaka にならない' });
    await openLook(app);
    const s = await app.state();
    const sel = targetsOf(s, 'select:accent:')[0]?.[0] ?? '';
    const got = { sel, accent: (await colors(app)).accent, kept: prefs(app).accentColor };
    await app.key('Escape');
    await app.area('shape', 'set_theme', { key: 'light' });
    assert.deepEqual(got, { sel: 'select:accent:Solarized Osaka の色（固定）', accent: '#2aa298ff', kept: 'indigo' });
  });
});

describe('（jade-rs）Jade・Deep Jade は出さず、設定に残っていれば Light・Dark（翡翠）で開く（2026-12-01 のユーザーの決め）', () => {
  it('（jade-rs）theme が jade なら Light、jade-deep なら Dark の色（強調色は既定の翡翠）。設定ファイルの theme は書き換えない', async () => {
    const got = {};
    for (const theme of ['jade', 'jade-deep']) {
      const app = await App.launch({ prefs: { theme, windowGlass: false } });
      const s = await app.state();
      const c = await colors(app);
      got[theme] = { theme: s.theme, pref: s.shape.look.theme, bg: c.bg, accent: c.accent };
      // 終える前に、設定ファイルに書く道（ほかの設定を変える）を通しても、theme は元の値のまま（Electron 版に戻しても同じ）
      await app.area('shape', 'set_shape', { key: 'block' });
      await app.waitFor(() => prefs(app).shape === 'block', { message: '設定ファイルに書かれない' });
      got[theme].saved = prefs(app).theme;
      app.kill();
    }
    assert.deepEqual(got, {
      jade: { theme: 'light', pref: 'light', bg: '#f9f8f6ff', accent: '#23876aff', saved: 'jade' },
      'jade-deep': { theme: 'dark', pref: 'dark', bg: '#373b41ff', accent: '#3fb58cff', saved: 'jade-deep' },
    });
  });

  // Jade のときに当てていた書式の色・配色（mdColors.jade・mdSchemeOf.jade）は、Light の分が無ければ、読むときに引き継ぐ。
  //   Light で色を変えたら Light の鍵に書き、Jade の分はそのまま残す（Electron 版に戻せば Jade の分で開く）
  it('（jade-rs）theme が jade で若竹を当てていた設定は、Light で若竹の色になる。Light で変えた色は light に書き、jade の分は残す', async () => {
    // 若竹（Electron 版の mdcolors.js の preset-wakatake）
    const wakatake = { mark: '#5f8f7c', heading: '#0f5d47', strong: '#0b1f17', em: '#14211c', strike: '#7b8f87', code: '#9a3412', link: '#1d5fa3', quote: '#3f9575', accent: '#c2410c' };
    const app = await App.launch({ prefs: { theme: 'jade', windowGlass: false, mdColors: { jade: wakatake }, mdSchemeOf: { jade: 'preset-wakatake' } } });
    try {
      const i = await app.area('settings', 'info');
      const got = { theme: i.theme, heading: i.md.heading, link: i.md.link, scheme: i.scheme };
      await app.area('settings', 'set_md_color', { key: 'heading', color: '#123456' });
      await app.waitFor(() => prefs(app).mdColors?.light?.heading === '#123456', { message: 'Light で変えた色が light の鍵に書かれない' });
      const p = prefs(app);
      got.saved = { light: p.mdColors.light, jade: p.mdColors.jade, schemeOf: p.mdSchemeOf };
      assert.deepEqual(got, {
        theme: 'light',
        heading: '#0f5d47',
        link: '#1d5fa3',
        scheme: 'preset-wakatake',
        saved: { light: { ...wakatake, heading: '#123456' }, jade: wakatake, schemeOf: { jade: 'preset-wakatake' } },
      });
    } finally {
      app.kill();
    }
  });
});

describe('（jade-rs）強調の色は、起動し直しても残る・知らない値は翡翠', () => {
  it('（jade-rs）Dark で accentColor が sky なら、強調色は Sky の 400。知らない値なら翡翠（Dark の今の強調色）', async () => {
    const got = {};
    for (const [name, accentColor] of [['sky', 'sky'], ['unknown', 'amber']]) {
      const app = await App.launch({ prefs: { theme: 'dark', windowGlass: false, accentColor } });
      got[name] = (await colors(app)).accent;
      app.kill();
    }
    assert.deepEqual(got, { sky: '#6ba8d9ff', unknown: '#3fb58cff' });
  });
});

// （jade-rs）強調色を字に使う所は --accent-text（R173）。--accent（塗り・線）は変えずに、字だけを地と面で 4.5 にする。
//   Ctrl+F の「Aa」をオンにしたときの字を描いた色で読み、オンの地（強調色の淡い塗り）と線は --accent のまま
describe('（jade-rs）強調色の字は --accent-text、塗りと線は --accent のまま', () => {
  for (const [theme, text, accent] of [['dark', '#57cca0', '#3fb58c'], ['light', '#1c7155', '#23876a']]) {
    it(`（jade-rs）${theme}: Ctrl+F の Aa をオンにすると、字は ${text}、枠の線は強調色 ${accent}`, async () => {
      const app = await App.launch({ files: { 'メモ.md': '# メモ\n本文の文\n' }, prefs: { theme, windowGlass: false } });
      try {
        await app.openMemo('メモ');
        await app.key('Ctrl+F');
        await app.click('#find-case');
        const c = await colors(app);
        const { glyphs, quads } = await app.painted('#find-case');
        const got = {
          accent: c.accent,
          accent_text: c.accent_text,
          glyph: [...new Set(glyphs.filter((g) => g.font?.text).map((g) => g.color.slice(0, 7)))],
          line: quads.some((q) => (q.border_color ?? '').startsWith(accent) && q.border_widths.some((w) => w > 0)),
        };
        assert.deepEqual(got, { accent: `${accent}ff`, accent_text: `${text}ff`, glyph: [text], line: true });
      } finally {
        app.kill();
      }
    });
  }
});

describe('（jade-rs）選んだ強調の色で、選んだ行・タブの塗りとリンク・タグの字を描く', () => {
  // ブロックの形の Light で Indigo を選び、描いた四角と字の色を読む（設定の値ではなく、描いた結果で確かめる）
  let app;
  before(async () => {
    app = await App.launch({
      files: { 'メモ.md': '# 見出し\n\n[リンク](https://example.com) と #タグ\n' },
      prefs: { theme: 'light', shape: 'block', windowGlass: false, accentColor: 'indigo' },
    });
    await app.resize(1200, 800);
    await app.openMemo('メモ');
    await app.mouse('move', 600, 700);
  });
  after(() => app?.kill());

  // 青みの色か（Indigo の 600・700 とその混ぜ物。翡翠の緑なら g が b より大きい）
  const bluish = (hex) => {
    const [r, g, b] = [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16));
    return b > g + 60 && b > r + 60;
  };

  it('（jade-rs）選んだタブ・選んだ行は Indigo を混ぜた塗り、リンク・タグは Indigo の 700', async () => {
    const c = await colors(app);
    const tab = (await app.painted('#tab-l-0')).quads.map((q) => q.background);
    const s = await app.state();
    const row = (await app.painted(`row:memo:${s.doc.file}`)).quads.map((q) => q.background);
    const glyphs = (await app.painted('#pane-l')).glyphs.map((g) => g.color);
    const got = {
      accent: c.accent,
      fillBluish: bluish(c.accent_fill),
      tab: tab.includes(c.accent_fill),
      row: row.includes(c.side_fill),
      link: glyphs.includes('#3245acff'),
    };
    assert.deepEqual(got, { accent: '#3a4fd1ff', fillBluish: true, tab: true, row: true, link: true });
  });
});
