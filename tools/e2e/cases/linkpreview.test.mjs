// Electron 版の test/e2e/linkpreview.test.js を書き起こしたもの（[[リンク]] のプレビュー）。
//   リンクにマウスを乗せると小窓が出ること、設定（乗せると出す / Ctrl で出す / 出さない）、見出しの節だけを出すこと、
//   未保存の編集を出すこと、閉じ方、題のクリックで開くこと、共有モードの範囲を確かめる。
//   小窓の中身は、状態の linkpreview.preview（描いている文字。伏せ字は「•」になる）で見る
import assert from 'node:assert/strict';
import { describe, it, before, after, App, X } from '../lib.mjs';

const SRC = '元のメモ\n\n[[手順]] と [[手順#後片付け]] と [[まだ無い]] と [[B社/別件]]\n\n最後の行\n';

describe('リンクのプレビュー', () => {
  let app;
  before(async () => {
    app = await App.launch({
      files: {
        'A社/元.md': SRC,
        'A社/手順.md': '# 手順\n\n## 準備\n準備の本文\n\npassword: hunter2\n\n## 後片付け\n片付けの本文\n',
        'B社/別件.md': '別件の本文\n',
      },
    });
    await app.openMemo('元');
    await app.select(0, 0); // カーソルをリンクの無い 1 行目に置く（リンクの行の記号を隠す）
  });
  after(() => app?.kill());

  // リンクの中の字（[[ の 2 字後ろ）の位置。Electron 版の [data-wiki="…"]
  const LINK = (inner) => SRC.indexOf(`[[${inner}]]`) + 3;
  // 本文の位置 pos の字にマウスを乗せる（null なら、リンクの無い 1 行目へ離す）。mods: 'Ctrl'
  const hover = async (pos, { mods = '' } = {}) => {
    const p = await app.charCenter(pos ?? 1);
    if (!p) throw new Error(`本文の位置 ${pos} を描いていません`);
    await app.hover(p.x, p.y, { mods });
  };
  const popup = async () => {
    const p = (await app.state()).linkpreview.preview;
    return p?.shown ? p.text : null;
  };
  const waitPopup = (want, message) =>
    app.waitFor((s) => {
      const p = s.linkpreview.preview;
      const t = p?.shown ? p.text : null;
      return want === null ? t === null : !!t && t.includes(want);
    }, { message });
  const away = async () => {
    await hover(null);
    await waitPopup(null, 'マウスを離しても、小窓が閉じません');
  };
  const setMode = (v) => app.setPrefs({ linkPreview: v });
  // 出ないこと: 乗せてから出すまでの待ち（0.5 秒）より長く待っても、小窓が出ない
  const staysHidden = (message) => assert.rejects(app.waitFor((s) => X(!!s.linkpreview.preview?.shown, !s.linkpreview.preview?.shown), { timeout: 1500 }), message);

  it('乗せると出す（既定）: 少し待つとリンク先の中身が出て、伏せ字は外れていない', async () => {
    await hover(LINK('手順'));
    assert.equal(await popup(), null, '乗せた直後に出た（通りがかりで出てしまう）');
    await waitPopup(X('準備の本文', '無い本文'), '乗せても小窓が出ません');
    const text = await popup();
    assert.ok(text.includes('片付けの本文'), 'メモ全体が出ていません');
    // 伏せ字は、描いた文字が「•」になっている（Electron 版の .cm-secret.cm-masked）
    assert.ok(!text.includes('hunter2') && text.includes('•'), 'パスワードが伏せ字になっていません');
    await away();
  });

  // マウスを乗せたままなら、小窓は閉じない（閉じる待ちの 250ms より長く待っても出ている）。
  //   前は、E2E の窓に OS のマウスの出来事が来ないので「窓にマウスが乗っていない」ままで、小窓の見張り（マウスが窓の外へ
  //   出たら閉じる。editor/assist.rs の preview_leave_watch）が、出てから 250ms で閉じていた。重いときに、出たのを見た
  //   次の読みや、題を押す前に閉じて落ちていた（「Esc で閉じ、…」「乗せると出す…」）
  it('（jade-rs）マウスを乗せたままなら、小窓は出たまま', async () => {
    await hover(LINK('手順'));
    await waitPopup('準備の本文', '乗せても小窓が出ません');
    await new Promise((r) => setTimeout(r, 1000));
    assert.ok((await popup())?.includes('準備の本文'), '乗せたままなのに、小窓が閉じた');
    await away();
  });

  it('[[メモ#見出し]] は、その見出しの節だけを出す', async () => {
    await hover(SRC.indexOf('[[手順#後片付け]]') + 3);
    await waitPopup('片付けの本文', '見出し付きのリンクで小窓が出ません');
    assert.ok(!(await popup()).includes(X('準備の本文', '片付けの本文')), 'ほかの節まで出ています');
    await away();
  });

  it('まだ無いメモには、まだ無いことを出す', async () => {
    await hover(LINK('まだ無い'));
    await waitPopup(X('まだ無いメモ', 'まだ有るメモ'), 'まだ無いメモの案内が出ません');
    await away();
  });

  it('リンク先をタブで開いていて未保存の編集があれば、その内容を出す', async () => {
    await app.openMemo('手順');
    // 仮開きをやめて、タブを残す（Electron 版はタブを押す。jade-rs は一覧の行のダブルクリック）
    await app.click('row:memo:vault/A社/手順.md', { clicks: 2 });
    await app.waitFor((s) => s.tabs.some((t) => t.file === 'vault/A社/手順.md' && !t.preview), { message: '手順のタブが残りません' });
    await app.setDoc('# 手順\n\n未保存の追記\n');
    await app.click('row:memo:vault/A社/元.md');
    await app.waitFor((s) => s.doc?.text.startsWith('元のメモ'), { message: '元のメモに戻れません' });
    await app.select(0, 0);
    await hover(LINK('手順'));
    await waitPopup(X('未保存の追記', '準備の本文'), '未保存の編集内容が出ません');
    await away();
  });

  it('Esc で閉じ、題のクリックでリンク先を開く', async () => {
    await hover(LINK('B社/別件'));
    await waitPopup('別件の本文', '小窓が出ません');
    await app.key('Escape');
    await waitPopup(null, 'Esc で閉じません');
    // 閉じたあと、乗せたままでは出し直さない（マウスを動かしていないので）。一度離れてから乗せ直す
    await hover(null);
    await hover(LINK('B社/別件'));
    await waitPopup('別件の本文', '小窓がもう一度出ません');
    await app.click('#link-preview-title');
    await app.waitFor((s) => s.doc?.title === X('別件', '元'), { message: '題のクリックで開きません' });
    await waitPopup(null, '開いたあとも小窓が残っています');
    await app.openMemo('元');
    await app.select(0, 0);
  });

  it('Ctrl で出す: Ctrl なしでは出ず、Ctrl を押しながら乗せるとすぐ出る', async () => {
    await setMode('ctrl');
    await hover(LINK('手順'));
    await staysHidden('「Ctrl で出す」なのに、Ctrl なしで出ました');
    await hover(null);
    await hover(LINK('手順'), { mods: 'Ctrl' });
    await waitPopup('手順', 'Ctrl を押しながら乗せても出ません');
    await away();
  });

  it('出さない: Ctrl を押しながら乗せても出ない', async () => {
    await setMode('off');
    await hover(LINK('手順'), { mods: 'Ctrl' });
    await staysHidden('「出さない」なのに出ました');
    await hover(null);
    await setMode('hover');
  });

  it('記号を見せているリンク（カーソルの行）は、Ctrl を押したときだけ出す', async () => {
    const at = SRC.indexOf('[[手順]]') + 3;
    await app.select(at, at);
    await hover(at);
    await staysHidden('記号を見せているリンクに、Ctrl なしで出ました');
    await hover(null);
    await hover(at, { mods: 'Ctrl' });
    // 「手順」は、前のケースで未保存の編集を入れたままなので、その内容が出る
    await waitPopup('未保存の追記', '記号を見せているリンクに、Ctrl を押しても出ません');
    await away();
    await app.select(0, 0);
  });

  it('共有モード: 範囲の外のメモ（別のフォルダ）・まだ無いメモは出さず、範囲の中は出す', async () => {
    await app.key('F5');
    await app.waitFor((s) => s.share.sharing, { message: '共有モードになりません' });
    await hover(LINK('B社/別件'), { mods: 'Ctrl' });
    await staysHidden('共有の範囲の外のメモが出ました');
    await hover(null);
    await hover(LINK('まだ無い'), { mods: 'Ctrl' });
    await staysHidden('共有モードで、まだ無いメモの案内が出ました');
    await hover(null);
    await hover(LINK('手順'), { mods: 'Ctrl' });
    await waitPopup('手順', '共有の範囲の中のメモが出ません');
    await away();
    await app.key('F5');
    await app.waitFor((s) => !s.share.sharing, { message: '共有モードが終わりません' });
  });
});

// 自分のメモへのリンク（目次の [[自分#節]] など）。2.6.0 で、乗せると落ちていた
//   （panicked at entity_map.rs: cannot read jade_gpui::editor::Editor while it is already being updated）。
//   小窓の中身を作る app/open.rs の preview_lister が、リンク先のメモの未保存の編集を見るために、開いている編集欄を読む。
//   リンク先が自分なら、それは今 update の中にある編集欄そのもの
describe('（jade-rs）自分のメモへのリンクのプレビュー', () => {
  const SELF = '自分のメモ\n\n[[自分]] と [[自分#後の節]]\n\n## 後の節\n節の本文\n';
  let app;
  before(async () => {
    app = await App.launch({ files: { '自分.md': SELF } });
    await app.openMemo('自分');
    await app.select(0, 0);
  });
  after(() => app?.kill());

  const hover = async (pos, { mods = '' } = {}) => {
    const p = await app.charCenter(pos ?? 1);
    if (!p) throw new Error(`本文の位置 ${pos} を描いていません`);
    await app.hover(p.x, p.y, { mods });
  };
  const waitPopup = (want, message) =>
    app.waitFor((s) => {
      const p = s.linkpreview.preview;
      const t = p?.shown ? p.text : null;
      return want === null ? t === null : !!t && t.includes(want);
    }, { message });
  const away = async () => {
    await hover(null);
    await waitPopup(null, 'マウスを離しても、小窓が閉じません');
  };

  it('（jade-rs）乗せて待つと、落ちずに自分の中身を出す', async () => {
    await hover(SELF.indexOf('[[自分]]') + 3);
    await waitPopup('節の本文', '自分へのリンクに乗せても、小窓が出ません');
    await away();
  });

  it('（jade-rs）Ctrl を押しながら乗せても落ちず、見出し付きならその節を出す', async () => {
    await hover(SELF.indexOf('[[自分#後の節]]') + 3, { mods: 'Ctrl' });
    await waitPopup('節の本文', '自分の見出しへのリンクに、Ctrl を押しても小窓が出ません');
    await away();
  });

  // ユーザーは「Ctrl を押しながら、同じメモの中のリンクを辿っていた」。Ctrl+クリックの前に、Ctrl を押して乗せた所で小窓を出す
  const ctrlClick = async (pos, mods = 'Ctrl') => {
    const p = await app.charCenter(pos);
    if (!p) throw new Error(`本文の位置 ${pos} を描いていません`);
    await app.hover(p.x, p.y, { mods });
    await app.clickAt(p.x, p.y, { mods });
  };
  const atLinkLine = async () => {
    await app.select(0, 0);
    await hover(null);
  };

  it('（jade-rs）Ctrl+クリックで自分へのリンクを辿っても落ちない', async () => {
    await atLinkLine();
    await ctrlClick(SELF.indexOf('[[自分]]') + 3);
    await app.waitFor((s) => s.doc?.title === '自分', { message: '自分のメモのままになりません' });
    await atLinkLine();
  });

  it('（jade-rs）Ctrl+クリックで自分の見出しへのリンクを辿ると、落ちずにその見出しへ移る', async () => {
    await atLinkLine();
    await ctrlClick(SELF.indexOf('[[自分#後の節]]') + 3);
    const heading = SELF.indexOf('## 後の節');
    await app.waitFor((s) => s.doc?.selection[1] >= heading, { message: '見出しへ移りません' });
    await atLinkLine();
  });

  it('（jade-rs）閲覧専用のときの、Ctrl 無しのクリックで自分へのリンクを辿っても落ちない', async () => {
    await app.key('Ctrl+Shift+E');
    await app.waitFor((s) => s.doc?.locked, { message: '閲覧専用になりません' });
    await atLinkLine();
    await ctrlClick(SELF.indexOf('[[自分#後の節]]') + 3, '');
    await app.waitFor((s) => s.doc?.selection[1] >= SELF.indexOf('## 後の節'), { message: '閲覧専用のクリックで見出しへ移りません' });
    await app.key('Ctrl+Shift+E');
    await app.waitFor((s) => !s.doc?.locked, { message: '閲覧専用が解けません' });
  });

  it('（jade-rs）分割した右のペインで、Ctrl+クリックで自分へのリンクを辿っても落ちない', async () => {
    await app.key('Ctrl+\\');
    // 分けた右のペインは空なので、同じメモを開く（1 つのメモのタブは 1 つのペインにだけあるので、左から右へ移る）
    await app.quickOpen('自分', 'vault/自分.md');
    await app.waitFor((s) => s.shortcuts.panes === 2 && s.doc?.title === '自分', { message: '分割した右のペインでメモを開けません' });
    await atLinkLine();
    await ctrlClick(SELF.indexOf('[[自分]]') + 3);
    await ctrlClick(SELF.indexOf('[[自分#後の節]]') + 3);
    await app.waitFor((s) => s.doc?.title === '自分', { message: '自分のメモのままになりません' });
    await hover(null);
  });

  it('（jade-rs）未保存の編集があれば、その内容を出す', async () => {
    const edited = `${SELF}\n未保存の追記\n`;
    await app.setDoc(edited);
    await app.select(0, 0);
    await hover(edited.indexOf('[[自分]]') + 3);
    await waitPopup('未保存の追記', '自分の未保存の編集が、小窓に出ません');
    await away();
  });

  // プレビューの中身は、編集欄の知らせ（WantPreview）でアプリが求める。前は Vault のメモの編集欄にだけ呼び返しを付けていて、
  //   保存前の新しいメモでは出なかった（Electron 版は、どの編集欄でも出す）
  it('（jade-rs）保存前の新しいメモでも、リンクに乗せると出す', async () => {
    await app.key('Ctrl+N');
    await app.waitFor((s) => s.doc && s.focus === 'editor', { message: '新しいメモの本文にフォーカスが来ない' });
    const body = '新しいメモの本文\n\n[[自分]] へ\n';
    await app.setDoc(body, 0);
    await app.select(0, 0);
    await hover(body.indexOf('[[自分]]') + 2);
    await waitPopup('節の本文', '新しいメモのリンクに乗せても、小窓が出ません');
    await away();
  });
});

// リンクの題の吹き出し（span_tip.rs。Electron 版の title 属性）と、プレビューの小窓の出し入れ（2026-12-02 に実機で見つけた）。
//   1. 小窓を出している間は、そのリンクの題の吹き出しを出さない。小窓の札（左上の題）に同じ名前が出ていて、吹き出しは
//      リンクの字の下半分と札を隠していた（わざと Electron 版と違える。docs/regressions.md。Electron 版の重なり方は見ていない）
//   2. 同じ行の別のリンクへ移ったら、吹き出しは今乗っているリンクのものにする（前は、前のリンクの題が前の場所に残った。
//      GPUI の吹き出しは文字の塊ごとで、塊の中で乗る字が変わっても作り直さないため）
describe('（jade-rs）リンクの題の吹き出しとプレビュー', () => {
  const SRC = '# しるべ\n\n上の段落です。自分の見出しへ: [[しるべ#奥の見出し]] と、自分そのものへ: [[しるべ]]\n\n別のメモへ: [[となりのメモ]]\n\n## 奥の見出し\n\n奥の本文です。\n';
  let app;
  before(async () => {
    app = await App.launch({ files: { 'しるべ.md': SRC, 'となりのメモ.md': 'となりの本文です。\n' } });
    await app.openMemo('しるべ');
    await app.select(0, 0);
  });
  after(() => app?.kill());

  // リンクの中の 1 字目（[[ の後ろ）の真ん中。dx で少し横にずらす（同じ字の上で、もう一度マウスを動かす）
  const at = async (inner, dx = 0) => {
    const p = await app.charCenter(SRC.indexOf(`[[${inner}]]`) + 2);
    if (!p) throw new Error(`[[${inner}]] を描いていません`);
    return { x: p.x + dx, y: p.y };
  };
  const moveTo = async (inner) => {
    for (const dx of [0, 1, 2]) {
      const p = await at(inner, dx);
      await app.hover(p.x, p.y);
    }
  };
  // 出ている吹き出しの文字（無ければ null）
  const tip = async () => (await app.elements('tooltip:')).find((e) => e.visible)?.id.slice('tooltip:'.length) ?? null;
  const popupText = async () => {
    const p = (await app.state()).linkpreview.preview;
    return p?.shown ? p.text : null;
  };
  // ms の間に、出た吹き出しの文字を全部集める
  const tipsDuring = async (ms) => {
    const seen = new Set();
    const end = Date.now() + ms;
    while (Date.now() < end) {
      await app.send('frame');
      const t = await tip();
      if (t) seen.add(t);
      await new Promise((r) => setTimeout(r, 40));
    }
    return [...seen];
  };
  const away = async () => {
    const p = await app.charCenter(1);
    await app.hover(p.x, p.y - 40);
    await app.waitFor((s) => !s.linkpreview.preview?.shown, { message: '小窓が閉じません' });
  };

  it('（jade-rs）小窓を出している間は、そのリンクの題の吹き出しを出さない', async () => {
    await app.setPrefs({ linkPreview: 'hover' });
    await moveTo('となりのメモ');
    await app.waitFor((s) => s.linkpreview.preview?.shown && s.linkpreview.preview.text.includes('となりの本文'), { message: '小窓が出ません' });
    const seen = await tipsDuring(1500);
    assert.deepEqual(seen, [], `小窓を出しているのに、吹き出しが出た: ${seen.join('・')}`);
    await away();
  });

  it('（jade-rs）小窓を出さない設定なら、リンクの題の吹き出しは今のまま出す', async () => {
    await app.setPrefs({ linkPreview: 'off' });
    await moveTo('となりのメモ');
    const seen = await tipsDuring(1500);
    assert.ok(seen.includes('となりのメモ'), `小窓を出さないのに、題の吹き出しが出ない: ${JSON.stringify(seen)}`);
    await app.setPrefs({ linkPreview: 'hover' });
    await away().catch(() => {});
  });

  it('（jade-rs）同じ行の別のリンクへ飛んで移ったら、前のリンクの吹き出しを残さない', async () => {
    await app.setPrefs({ linkPreview: 'off' });
    await moveTo('しるべ#奥の見出し');
    const first = await tipsDuring(1500);
    assert.ok(first.includes('しるべ#奥の見出し'), `前提: 1 つ目のリンクの吹き出しが出ない: ${JSON.stringify(first)}`);
    // 間を通らずに、同じ行の 2 つ目のリンクへ（drive.ps1 の move と同じ）
    await moveTo('しるべ');
    await new Promise((r) => setTimeout(r, 200));
    const after = await tipsDuring(1500);
    assert.ok(!after.includes('しるべ#奥の見出し'), `2 つ目のリンクへ移ったのに、1 つ目のリンクの吹き出しが残った: ${JSON.stringify(after)}`);
    await app.setPrefs({ linkPreview: 'hover' });
    await away().catch(() => {});
  });

  it('（jade-rs）同じ行の別のリンクへ飛んで移ったら、小窓は新しいリンクの中身で、新しいリンクの下に出る（右の端では寄せる）', async () => {
    await app.setPrefs({ linkPreview: 'hover' });
    await moveTo('しるべ#奥の見出し');
    await app.waitFor((s) => s.linkpreview.preview?.shown && s.linkpreview.preview.text.includes('しるべ › 奥の見出し'), { message: '1 つ目のリンクの小窓が出ません' });
    await moveTo('しるべ');
    await app.waitFor((s) => s.linkpreview.preview?.shown && !s.linkpreview.preview.text.includes('›'), { message: '2 つ目のリンクの小窓に変わりません' });
    const card = (await app.bounds('#link-preview')).bounds;
    const b = await at('しるべ');
    const [vw] = (await app.state()).viewport;
    // 小窓は、新しいリンクの字の左端から始まる。右の端に収まらないときは左へ寄せる（linkpreview.js 190 行）が、
    //   新しいリンクの字の上には掛かる
    assert.ok(card[0] <= b.x && b.x <= card[0] + card[2], `小窓 ${JSON.stringify(card)} が、2 つ目のリンク（x ${b.x.toFixed(0)}）の下に無い`);
    assert.ok(card[0] + card[2] <= vw, `小窓が窓の右の端からはみ出す: ${JSON.stringify(card)}・窓の幅 ${vw}`);
    assert.ok(card[1] > b.y, '小窓がリンクの行の下に無い');
    await away();
  });
});

// 小窓は、乗せているリンク自身に被らない（2026-12-04 にユーザーが見つけた。被るとそのリンクを押せない）。
//   リンクの行が、下にも上にも小窓が入らない帯にあると、前は、上の端を 8px で止めた小窓がリンクの行まで覆った。
//   Electron 版の place（linkpreview.js 182〜193 行）にも同じ止め方があるが、jade-rs はわざと違える（小窓の高さを縮めてリンクを空ける。docs/PARITY.md）。
//   小窓とリンクの四角は、状態の linkpreview.preview の card（描いた小窓の枠）と link（乗せているリンクの行）・area（編集欄）
describe('（jade-rs）リンクのプレビューの小窓は、乗せているリンクに被らない', () => {
  // 本文の欄に収まる行数で、全部の行を描かせる（窓の高さ 780 で 18 行。行の間は空けない）
  const LINES = 18;
  const row = (i) => `行${String(i).padStart(2, '0')} [[長い手順]] の説明`;
  const SRC = `元のメモ\n\n${Array.from({ length: LINES }, (_, i) => row(i)).join('\n')}\n`;
  // 開くメモの題。紙の頭の題の字が、上に出た小窓の下まで届く長さにする（小窓の中身に無い字だけで書く）
  const HOME = 'モトメモダイメイノナガサヲミルタメノダイ';
  // 中身が上限（420px）を超えて伸びる、長いリンク先
  const LONG = `# 長い手順\n\n${Array.from({ length: 60 }, (_, i) => `手順の本文 ${i + 1} 行目です。`).join('\n\n')}\n`;
  let app;
  before(async () => {
    app = await App.launch({ files: { [`${HOME}.md`]: SRC, '長い手順.md': LONG } });
    await app.resize(1200, 780);
    await app.openMemo(HOME);
    await app.select(0, 0);
  });
  after(() => app?.kill());

  // i 行目のリンクの字（[[ の 2 字後ろ）の位置
  const linkPos = (i) => SRC.indexOf(row(i)) + row(i).indexOf('[[') + 3;
  const away = async () => {
    const p = await app.charCenter(1);
    await app.hover(p.x, p.y);
    await app.waitFor((s) => !s.linkpreview.preview?.shown, { message: 'マウスを離しても、小窓が閉じません' });
  };
  // i 行目のリンクに乗せて、出た小窓の状態（card・link・area）を返す
  const open = async (i) => {
    const p = await app.charCenter(linkPos(i));
    if (!p) throw new Error(`行 ${i} のリンクを描いていません`);
    await app.hover(p.x, p.y);
    await app.waitFor((s) => s.linkpreview.preview?.shown && s.linkpreview.preview.card, { message: `行 ${i} のリンクに乗せても、小窓が出ません` });
    return (await app.state()).linkpreview.preview;
  };
  const overlaps = (c, l) => c[1] < l[1] + l[3] && l[1] < c[1] + c[3];
  // 全部の行に乗せて、四角を集める（2 つのケースで 1 回だけ）
  let surveyed;
  const survey = () =>
    (surveyed ??= (async () => {
      const rows = [];
      for (let i = 0; i < LINES; i++) {
        rows.push({ i, ...(await open(i)) });
        await away();
      }
      return rows;
    })());

  it('（jade-rs）リンクの行がどこにあっても、小窓はリンクの行と縦に重ならず、編集欄の中に収まる', async () => {
    const rows = await survey();
    const bad = rows.filter(({ card, link, area }) => {
      const gap = card[1] >= link[1] + link[3] ? card[1] - (link[1] + link[3]) : link[1] - (card[1] + card[3]);
      // 6px 空ける（描いた枠の 1 画素の揺れを 1px 見る）。編集欄の上下 8px の内側に収まる
      const inside = card[1] >= area[1] + 8 - 1 && card[1] + card[3] <= area[1] + area[3] - 8 + 1;
      return !X(!overlaps(card, link) && gap >= 6 - 1 && inside, false);
    });
    assert.deepEqual(
      bad.map(({ i, card, link, area }) => `行 ${i}: 小窓 ${JSON.stringify(card.map(Math.round))}・リンク ${JSON.stringify(link.map(Math.round))}・編集欄 ${JSON.stringify(area.map(Math.round))}`),
      [],
      '小窓がリンクに被る・編集欄からはみ出す行がある',
    );
    // 前提: 全部入る行（小窓が自然な高さ）と、入らず縮める帯の行の両方がある
    const natural = Math.max(...rows.map((r) => r.card[3]));
    assert.ok(rows.some((r) => r.card[3] >= natural - 1), '前提: 小窓が縮まない行が無い');
    assert.ok(rows.some((r) => r.card[3] < natural - 1 || overlaps(r.card, r.link)), '前提: 小窓が入らない帯の行が無い（窓の高さに対して、行の数が合わない）');
  });

  // 置き方が使う高さが、描く小窓より大きいと（前は 12px ほど）、上に置いた小窓の下の端とリンクの行の間が、決めの 6px より広く空いた
  //   （親の実機。2026-12-06。下に置いた小窓は、上の端をリンクの 6px 下に置くので、間は 6px のまま）
  it('（jade-rs）上に置いた小窓の下の端と、リンクの行の間は、決めの 6px（下に置いたときの上の端と同じ）', async () => {
    const rows = await survey();
    const above = rows.filter((r) => r.card[1] + r.card[3] <= r.link[1]);
    const below = rows.filter((r) => r.card[1] >= r.link[1] + r.link[3]);
    assert.ok(above.length >= 1 && below.length >= 1, `前提: 上に置いた行 ${above.length} 件・下に置いた行 ${below.length} 件（どちらも要る）`);
    const gaps = (xs, f) => xs.map((r) => `行 ${r.i}: ${f(r).toFixed(1)}px`);
    // 窓の倍率 1.25 では、小窓の上の端と高さが画面の画素にそろえて別々に丸まり、間が 1.2px ずれることがある（2026-12-22。
    //   置き方は 6px を頼んでいる）。目に見えない丸めなので、1.5px まで許す
    const bad = (xs, f) => xs.filter((r) => Math.abs(f(r) - X(6, 18)) > 1.5);
    assert.deepEqual(gaps(bad(above, (r) => r.link[1] - (r.card[1] + r.card[3])), (r) => r.link[1] - (r.card[1] + r.card[3])), [], '上に置いた小窓の下の端とリンクの行の間が、6px（±1）でない');
    assert.deepEqual(gaps(bad(below, (r) => r.card[1] - (r.link[1] + r.link[3])), (r) => r.card[1] - (r.link[1] + r.link[3])), [], '下に置いた小窓の上の端とリンクの行の間が、6px（±1）でない');
  });

  it('（jade-rs）小窓が入らない帯の行でも、そのリンクの字を Ctrl+クリックするとリンク先が開く', async () => {
    const rows = await survey();
    const natural = Math.max(...rows.map((r) => r.card[3]));
    const band = rows.filter((r) => r.card[3] < natural - 1 || overlaps(r.card, r.link)).map((r) => r.i);
    assert.ok(band.length >= 1, '前提: 帯の行が無い');
    // 帯の上の端・真ん中・下の端の行
    for (const i of new Set([band[0], band[Math.floor(band.length / 2)], band[band.length - 1]])) {
      await open(i);
      const p = await app.charCenter(linkPos(i));
      await app.clickAt(p.x, p.y, { mods: 'Ctrl' });
      await app.waitFor((s) => s.doc?.title === X('長い手順', HOME), { message: `行 ${i} のリンクを押しても、リンク先が開きません（小窓が覆っている）` });
      await app.openMemo(HOME);
      await app.select(0, 0);
      // マウスを、リンクの無い 1 行目へ戻す（前のリンクに乗ったままだと、同じリンク先への次の乗せ直しを、乗せ直しと見なさない）
      await away();
    }
  });

  // （jade-rs）小窓が編集欄の上の方に出ると、開いているメモの題とタグの行（紙の頭。本文の一覧とは別に、編集欄の後に描く）が、
  //   小窓の上に重なって描かれ、そこを押すと題の欄が受けた（親が見つけた。2026-12-04。小窓を上に縮めて置く直しで目立った）。
  //   小窓は、題・タグの行より上に描き、重なった所の押す・乗せるも小窓が受ける
  it('（jade-rs）小窓が紙の頭（題・タグの行）に重なっても、小窓が上に描かれ、重なった所を押すと小窓が受ける', async () => {
    const rows = await survey();
    const title = (await app.elements('title-field')).find((e) => e.id === 'title-field' && e.visible)?.bounds;
    assert.ok(title, '前提: 題の欄が描かれていません');
    const cut = (a, b) => {
      const x = Math.max(a[0], b[0]);
      const y = Math.max(a[1], b[1]);
      return [x, y, Math.min(a[0] + a[2], b[0] + b[2]) - x, Math.min(a[1] + a[3], b[1] + b[3]) - y];
    };
    // 小窓の頭（題の帯）が題の欄に重なる行（重なりの一番大きい行）
    const hit = rows.map((r) => ({ ...r, ov: cut(r.card, title) })).filter((r) => r.ov[2] > 20 && r.ov[3] > 10).sort((a, b) => b.ov[3] - a.ov[3])[0];
    assert.ok(hit, `前提: 小窓が題の欄に重なる行がありません（題 ${JSON.stringify(title)}）`);
    const { card } = await open(hit.i);
    const ov = cut(card, title);
    // 描いた順: 題の欄の字で、小窓の四角に重なる物は、小窓の地より前に描かれている（小窓の下に隠れる）
    const p = await app.painted({ x: card[0], y: card[1], w: card[2], h: card[3] });
    const near = (a, b) => Math.abs(a - b) <= 1.5;
    const bg = p.quads.find((q) => near(q.bounds[0], card[0]) && near(q.bounds[1], card[1]) && near(q.bounds[2], card[2]) && q.background && !q.background.endsWith('00'));
    assert.ok(bg, '前提: 小窓の地の四角が見つかりません');
    const head = await app.painted('#title-field');
    const inCard = (r) => r[0] < card[0] + card[2] && card[0] < r[0] + r[2] && r[1] < card[1] + card[3] && card[1] < r[1] + r[3];
    // 枠で読むので、小窓の字も入る。紙の頭の字（題と「+ タグ」）だけを見る（小窓の中身にこれらの字は無い）
    const own = new Set([...HOME, '+', 'タ', 'グ']);
    const over = head.glyphs.filter((g) => own.has(g.font?.text) && g.color && !g.color.endsWith('00') && inCard(g.visible) && g.order > bg.order);
    assert.deepEqual(over.map((g) => g.font?.text ?? '絵'), [], '小窓の上に、題の欄の字が描かれています');
    // 乗せる・押す: 小窓の中身が、紙の頭の題の欄に重なった所の真ん中。小窓の題の帯（押すとリンク先を開いて閉じる）は除く
    //   （2026-12-21 から、題の帯は小窓の上の枠の中にある。前の窓枠の形では、枠の線の上に載せていた）
    const band = (await app.elements('link-preview-title')).find((e) => e.visible)?.bounds;
    const from = band ? Math.max(ov[1], band[1] + band[3] + 1) : ov[1];
    assert.ok(from < ov[1] + ov[3] - 2, `前提: 題の帯の下に、題の欄と重なった所がありません（重なり ${JSON.stringify(ov)}・帯 ${JSON.stringify(band)}）`);
    const at = { x: ov[0] + ov[2] / 2, y: (from + ov[1] + ov[3]) / 2 };
    await app.hover(at.x, at.y);
    // 乗せたまま、閉じる待ち（250ms）より長い間、小窓は出たまま（題の欄が乗せた判定を取ると、小窓から出たとみなして閉じる）
    await app.holds((s) => s.linkpreview.preview?.shown, { ms: 600, message: '重なった所に乗せたら、小窓が閉じました（題の欄が乗せた判定を取った）' });
    // 押すと、小窓の中身（編集欄の中の部品）が受ける。題の欄が受けると、小窓の外を押したとみなして閉じ、入力は題の欄へ移る
    await app.clickAt(at.x, at.y);
    await app.holds((s) => s.linkpreview.preview?.shown, { ms: 300, message: '重なった所を押したら、小窓が閉じました（題の欄が押されたとみなした）' });
    assert.equal((await app.state()).focus, 'editor', '重なった所を押したら、入力が編集欄の外（題の欄）へ移りました');
    await app.openMemo(HOME);
    await app.select(0, 0);
    await away();
  });
});

// 折り返して 2 段になったリンク: 小窓は、乗せているリンクのどの段にも被らない（前の直しの控え。2026-12-04 に報告に書き、2026-12-06 に直す）。
//   小窓の置き場所は、リンクの始まりの字の枠（高さは 1 段）だけを見ていたので、下に置いた小窓が、リンクの 2 段目を覆った。
//   リンクの四角は、始まりの字と終わりの字の位置（app.point）から、ここで求める（状態の link の写しではなく）。
//   乗せているリンクは、Ctrl+クリックで開ける
describe('（jade-rs）折り返して 2 段になったリンクに、小窓は被らない', () => {
  // 本文の幅（約 830px）に収まらない長さの名前（1 字 16px の全角 68 字）
  const NAME = '二段に折り返すほど長い名前の手順書'.repeat(4);
  const LINES = 6;
  const SRC = `元のメモ\n\n${Array.from({ length: LINES }, (_, i) => `行${i} [[${NAME}]] の続き`).join('\n')}\n`;
  const BODY = `# ${NAME}\n\n${Array.from({ length: 60 }, (_, i) => `手順の本文 ${i + 1} 行目です。`).join('\n\n')}\n`;
  let app;
  before(async () => {
    app = await App.launch({ files: { '元.md': SRC, [`${NAME}.md`]: BODY } });
    await app.resize(1200, 780);
    await app.openMemo('元');
    await app.select(0, 0);
  });
  after(() => app?.kill());

  // i 行目のリンクの、始まりの字・終わりの字の位置
  const first = (i) => SRC.indexOf(`行${i} [[`) + `行${i} [[`.length;
  const last = (i) => first(i) + NAME.length - 1;
  const away = async () => {
    const p = await app.charCenter(1);
    await app.hover(p.x, p.y);
    await app.waitFor((s) => !s.linkpreview.preview?.shown, { message: 'マウスを離しても、小窓が閉じません' });
  };
  // i 行目のリンクの四角（始まりの段の上の端から、終わりの段の下の端まで）。折り返していなければ、その場で落とす
  const linkRect = async (i) => {
    const a = await app.point(first(i));
    const z = await app.point(last(i));
    if (!a || !z) throw new Error(`行 ${i} のリンクを描いていません`);
    assert.ok(z.y > a.y + a.h / 2, `前提: 行 ${i} のリンクが折り返していません（始まり y ${a.y}・終わり y ${z.y}）`);
    return { a, z, rect: [a.x, a.y, 2, z.y + z.h - a.y] };
  };
  const open = async (i) => {
    const { a } = await linkRect(i);
    const c = await app.charCenter(first(i));
    await app.hover(c.x, c.y);
    await app.waitFor((s) => s.linkpreview.preview?.shown && s.linkpreview.preview.card, { message: `行 ${i} のリンクに乗せても、小窓が出ません` });
    return { ...(await linkRect(i)), card: (await app.state()).linkpreview.preview.card, y: a.y };
  };

  it('（jade-rs）小窓は、リンクの始まりの段にも終わりの段にも被らず、6px 空く', async () => {
    const bad = [];
    for (let i = 0; i < LINES; i++) {
      const { rect, card } = await open(i);
      const gap = card[1] >= rect[1] + rect[3] ? card[1] - (rect[1] + rect[3]) : rect[1] - (card[1] + card[3]);
      const overlap = card[1] < rect[1] + rect[3] && rect[1] < card[1] + card[3];
      if (!X(!overlap && gap >= 5, false)) bad.push(`行 ${i}: 小窓 ${JSON.stringify(card.map(Math.round))}・リンク（2 段分）${JSON.stringify(rect.map(Math.round))}`);
      await away();
    }
    assert.deepEqual(bad, [], '小窓が、折り返したリンクの段に被る');
  });

  it('（jade-rs）リンクの終わりの段の字を Ctrl+クリックすると、リンク先が開く', async () => {
    for (const i of [0, Math.floor(LINES / 2), LINES - 1]) {
      await open(i);
      const c = await app.charCenter(last(i));
      await app.clickAt(c.x, c.y, { mods: 'Ctrl' });
      await app.waitFor((s) => s.doc?.title === X(NAME, '元'), { message: `行 ${i} のリンクの終わりの段を押しても、リンク先が開きません（小窓が覆っている）` });
      await app.openMemo('元');
      await app.select(0, 0);
      await away();
    }
  });
});

// 短いプレビュー: 中身が小窓に収まるのに、中の一覧が余分にスクロールできた（親の疑い。2026-12-06）。
//   中身の欄の高さに、上 4px・下 10px の余白（.lp-body の padding）まで含めていたので、一覧の高さが中身より 14px ほど低かった
describe('（jade-rs）短いプレビューは、中身が余分にスクロールしない', () => {
  const SRC = '元のメモ\n\n[[短い手順]] へ\n';
  const SHORT = '# 短い手順\n\n手順の本文 1 行目です。\n手順の本文 2 行目です。\n';
  let app;
  before(async () => {
    app = await App.launch({ files: { '元.md': SRC, '短い手順.md': SHORT } });
    await app.openMemo('元');
    await app.select(0, 0);
  });
  after(() => app?.kill());

  it('（jade-rs）中身が上限に届かないとき、中身の一覧は、スクロールできる量が無い', async () => {
    const c = await app.charCenter(SRC.indexOf('[[短い手順]]') + 3);
    await app.hover(c.x, c.y);
    await app.waitFor((s) => s.linkpreview.preview?.shown && s.linkpreview.preview.card, { message: '小窓が出ません' });
    const { body, card, area } = (await app.state()).linkpreview.preview;
    assert.ok(card[3] < 300, `前提: 短い中身のはずが、小窓が高い（${card[3]}px）`);
    assert.ok(X(body[1] < 1, false), `中身が収まるのに、中の一覧が ${body[1].toFixed(1)}px 余分にスクロールできる（一覧の高さ ${body[0].toFixed(1)}px）`);
    assert.ok(card[1] + card[3] <= area[1] + area[3], '小窓が編集欄の下にはみ出す');
  });
});

// 短いプレビューの中でホイールを回すと、中身が 15px ほど動いた（親の実機の確かめ。2026-12-06）。
//   中の編集欄の一覧には、上 8px・下 8px の余白が付く。一覧の高さを求めるとき（fit_preview_height）は、行の高さの合計だけを数えて
//   この余白を数えていなかったので、中身が収まるのに、余白の分だけスクロールできた。状態の body（スクロールできる量）は、
//   この余白を数えない値なので 0 のまま通っていた。使う人に見えること（ホイールを回しても字の位置が変わらない）を、画素で見る
for (const [theme, shape] of [['light', 'frame'], ['dark', 'block'], ['light', 'ledger']]) {
  describe(`（jade-rs）短いプレビューの中でホイールを回しても、中身は動かない（${theme}・${shape}）`, () => {
    const SRC = '元のメモ\n\n[[短い手順]] へ\n';
    const SHORT = '# 短い手順\n\n手順の本文 1 行目です。\n手順の本文 2 行目です。\n';
    let app;
    before(async () => {
      app = await App.launch({ files: { '元.md': SRC, '短い手順.md': SHORT }, prefs: { theme, shape } });
      await app.resize(1200, 760);
      await app.openMemo('元');
      await app.select(0, 0);
    });
    after(() => app?.kill());

    it('（jade-rs）小窓の中で 2 目盛り回しても、中身の画素が変わらない', async () => {
      const c = await app.charCenter(SRC.indexOf('[[短い手順]]') + 3);
      await app.hover(c.x, c.y);
      await app.waitFor((s) => s.linkpreview.preview?.shown && s.linkpreview.preview.card, { message: '小窓が出ません' });
      const [x, y, w, h] = (await app.state()).linkpreview.preview.card;
      assert.ok(h < 300, `前提: 短い中身のはずが、小窓が高い（${h}px）`);
      // 題の行（乗せると下線が付く）と、右の端のスクロールバーを除いた、中身の所
      const body = { x: Math.round(x) + 12, y: Math.round(y) + 48, w: Math.round(w) - 40, h: Math.round(h) - 60 };
      await app.hover(x + w / 2, y + h / 2);
      await new Promise((r) => setTimeout(r, 300));
      const before = await app.pixels(body);
      await app.wheelAt(x + w / 2, y + h / 2, 2);
      await new Promise((r) => setTimeout(r, 400));
      const after = await app.pixels(body);
      assert.ok((await app.state()).linkpreview.preview?.shown, '回したら小窓が閉じました');
      assert.ok(X(Buffer.compare(before.data, after.data) === 0, false), '中身が収まるのに、ホイールで中身が動きました');
    });
  });
}

// 折り返したリンクの 2 段目で、リンクの始まりより左の字に乗せると、小窓が出ない（前からある。親の実機の確かめ。2026-12-06）。
//   小窓を閉じる見張り（preview_leave_watch）は、マウスが「小窓とリンクの枠の合わせた四角」の外へ出ると閉じる。リンクの枠は
//   始まりの字 1 字ぶんの幅しか無く、2 段目の字のうち始まりの字より左にあるもの（折り返した段は、本文の左の端から始まる）は、
//   その四角の外にあるので、出た小窓がすぐ閉じる。1 段目でも、始まりから小窓の幅（560px）より右の字は同じ
describe('（jade-rs）折り返したリンクの、どの字に乗せても、小窓が出て残る', () => {
  const NAME = '二段に折り返すほど長い名前の手順書'.repeat(4);
  const SRC = `元のメモ\n\n行0 [[${NAME}]] の続き\n行1 [[${NAME}]] の続き\n`;
  const BODY = `# ${NAME}\n\n${Array.from({ length: 6 }, (_, i) => `手順の本文 ${i + 1} 行目です。`).join('\n\n')}\n`;
  let app;
  before(async () => {
    app = await App.launch({ files: { '元.md': SRC, [`${NAME}.md`]: BODY } });
    await app.resize(1200, 780);
    await app.openMemo('元');
    await app.select(0, 0);
  });
  after(() => app?.kill());

  const first = SRC.indexOf('行1 [[') + '行1 [['.length;
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  const away = async () => {
    const p = await app.charCenter(1);
    await app.hover(p.x, p.y);
    await app.waitFor((s) => !s.linkpreview.preview?.shown, { message: 'マウスを離しても、小窓が閉じません' });
  };
  // リンクの字ごとの段（始まりの字より下にある字は 2 段目）
  const rows = async () => {
    const a = await app.point(first);
    const out = [];
    for (let k = 0; k < NAME.length; k++) {
      const p = await app.point(first + k);
      out.push({ k, second: p.y > a.y + a.h / 2, x: p.x });
    }
    return { a, out };
  };

  it('（jade-rs）2 段目の字（始まりの字より左のものも）に乗せると小窓が出て、離れるまで出たまま', async () => {
    const { a, out } = await rows();
    const second = out.filter((r) => r.second);
    assert.ok(second.length >= 4 && second[0].x < a.x - 20, `前提: 2 段目の頭がリンクの始まりより左にあるはず（始まり x ${a.x}・2 段目の頭 x ${second[0]?.x}）`);
    // 2 段目の頭・2 字目・始まりと同じ位置の字・始まりより右の字
    const picks = [second[0], second[1], second.find((r) => r.x >= a.x) ?? second.at(-1), second.at(-1)];
    const bad = [];
    for (const r of picks) {
      await away();
      const c = await app.charCenter(first + r.k);
      await app.hover(c.x, c.y);
      try {
        await app.waitFor((s) => s.linkpreview.preview?.shown && s.linkpreview.preview.card, { timeout: 2500, message: '小窓が出ません' });
        await sleep(900);
        if (!(await app.state()).linkpreview.preview?.shown) bad.push(`2 段目の ${r.k} 字目（x ${Math.round(c.x)}）: 出たが、すぐ閉じた`);
      } catch {
        bad.push(`2 段目の ${r.k} 字目（x ${Math.round(c.x)}）: 小窓が出ない`);
      }
    }
    assert.deepEqual(X(bad, ['x']), [], 'リンクの字に乗せても、小窓が出て残りません');
  });

  it('（jade-rs）1 段目の、始まりから小窓の幅より右の字に乗せても、小窓が出て残る', async () => {
    const { a, out } = await rows();
    const far = out.filter((r) => !r.second && r.x > a.x + 600).at(-1);
    assert.ok(far, `前提: 1 段目に、始まりから 600px より右の字があるはず（始まり x ${a.x}）`);
    await away();
    const c = await app.charCenter(first + far.k);
    await app.hover(c.x, c.y);
    await app.waitFor((s) => s.linkpreview.preview?.shown && s.linkpreview.preview.card, { timeout: 2500, message: '小窓が出ません' });
    await sleep(900);
    assert.ok(X((await app.state()).linkpreview.preview?.shown, false), `1 段目の ${far.k} 字目（x ${Math.round(c.x)}）: 出たが、すぐ閉じた`);
  });

  it('（jade-rs）2 段目の頭の字は、指の形になり、Ctrl+クリックでリンク先が開く', async () => {
    const { out } = await rows();
    const head = out.find((r) => r.second);
    await away();
    const c = await app.charCenter(first + head.k);
    await app.hover(c.x, c.y, { mods: 'Ctrl' });
    await sleep(300);
    assert.equal((await app.state()).pointer.cursor, X('pointer', 'default'), '2 段目の頭の字が、指の形になりません');
    await app.clickAt(c.x, c.y, { mods: 'Ctrl' });
    await app.waitFor((s) => s.doc?.title === NAME, { message: '2 段目の頭の字を Ctrl+クリックしても、リンク先が開きません' });
  });
});
