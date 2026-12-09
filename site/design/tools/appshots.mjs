// 下絵に使う、実物の Jade の画面を撮る。手元のサーバー（node site/serve.mjs。4173）の「動かせる画面」を開き、
// テーマを替え、メモを開いて、1280×800（倍率 1.5 → 1920×1200）で site/design/app/ に書き出す。
// 使い方: node site/design/tools/appshots.mjs [名前 …]   名前を省くと全部撮る
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { launch, sleep } from './cdp.mjs';

const BASE = process.env.SITE_URL || 'http://localhost:4173';
const out = path.join(path.dirname(fileURLToPath(import.meta.url)), '..', 'app');

// name: ファイル名。theme: アプリの設定の値（形は、テーマが決める帳面か、既定の窓枠）。
// memo: Ctrl+P で開くメモの名前の一部（無ければ最初のメモ）。find: Ctrl+P に打ったまま、候補を出して撮る。palette: Ctrl+P を押しただけで撮る。
// panel: 右の情報パネルを開く（幅が要るので 1480×860 で撮る）。size: 撮る大きさ（省くと 1280×800）。collapse: サイドバーを畳む
// vars: 変数付きコピーの窓を開いて、空いている欄に入れる値。side: 一覧の幅（px）
// run: 撮る前に、画面の中で動かす式（下絵のページが実物を動かすのと同じ、DOM の操作）。keepFocus: 本文のカーソルを残す
const THEMES = { dark: 'dark', light: 'light', jade: 'jade', deep: 'jade-deep', osaka: 'solarized-osaka', okinawa: 'solarized-okinawa', ledger: 'ledger' };
// 最初の見出し（## 手順）を押して、その行にカーソルを入れる。カーソルのある行だけ、元の文字に戻る
const CLICK_H2 = `(() => { const h = document.querySelector('.cm-h2'), b = h.getBoundingClientRect(); const o = { bubbles: true, cancelable: true, view: window, clientX: b.x + 30, clientY: b.y + 22, button: 0, buttons: 1, detail: 1 }; h.dispatchEvent(new MouseEvent('mousedown', o)); h.dispatchEvent(new MouseEvent('mouseup', { ...o, buttons: 0 })); h.dispatchEvent(new MouseEvent('click', { ...o, buttons: 0 })); })()`;
const SHOTS = [
  ...Object.entries(THEMES).map(([k, theme]) => ({ name: `${k}-memo`, theme })),
  ...['ledger', 'osaka', 'dark', 'deep'].map((k) => ({ name: `${k}-diagram`, theme: THEMES[k], memo: 'デプロイの流れ' })),
  ...['ledger', 'osaka', 'dark'].map((k) => ({ name: `${k}-links`, theme: THEMES[k], memo: 'デプロイの流れ', panel: true })),
  ...['osaka', 'ledger', 'deep'].map((k) => ({ name: `${k}-find`, theme: THEMES[k], find: '手順' })),
  { name: 'osaka-tall', theme: THEMES.osaka, size: [1000, 900] }, // C 案の、縦に長い枠（1440×900 で 906×815）に形を合わせた 1 枚
  // 幅 1000 で撮ると、本文の列（359〜964）が丸ごと入る。切り抜いても、枠や表が右端で切れない
  { name: 'light-tall', theme: THEMES.light, size: [1000, 920] },
  { name: 'deep-diagram-tall', theme: THEMES.deep, memo: 'デプロイの流れ', size: [1000, 920] },
  // サイドバーを畳んだ、幅の狭い窓。窓の全体が、切り抜かずに入る（Ctrl+P の窓は題名の欄に出るので、切り抜くと端が切れる）
  { name: 'light-find', theme: THEMES.light, find: '手順', size: [660, 640], collapse: true },
  { name: 'light-links', theme: THEMES.light, memo: 'デプロイの流れ', panel: true },
  // スマホ幅のページ用: サイドバーを畳んだ、幅の狭い窓（440×760）。343px の欄に、窓の全体が切れずに入る
  ...Object.entries(THEMES).map(([k, theme]) => ({ name: `${k}-phone`, theme, size: [440, 760], collapse: true })),
  // A 案の図 2・図 3: 本文の列（358〜974）が丸ごと入る幅。表の下端（913）まで入る高さ
  { name: 'ledger-tall', theme: THEMES.ledger, size: [1000, 1000] },
  { name: 'ledger-diagram-tall', theme: THEMES.ledger, memo: 'デプロイの流れ', size: [1000, 1000] },
  // A 案のスマホ幅の図 2・図 3: 幅の狭い窓を、表の下端・式の下まで入る高さで撮る
  { name: 'ledger-phone-tall', theme: THEMES.ledger, size: [440, 1180], collapse: true },
  { name: 'ledger-diagram-phone', theme: THEMES.ledger, memo: 'デプロイの流れ', size: [440, 1000], collapse: true },
  // B 案（テーマ「Jade」）。最初の 1 画面は、横に長い窓（1320×560）を、置く大きさのまま撮る。
  // 背の低い画面（高さ 820px 以下）では、見出しと入手のボタンが 1 画面目に入るよう、低い窓（1320×480）に替える
  // 高さは、本文・一覧・タグの欄の下端が、行の切れ目に来る値にする（570 ではチェックリストの後、480 では見出し「手順」の後で切れる）。
  // 前は 475 で撮っていた。実物の窓は、高さ 480px より低くならない（Electron 版 main/window.js 40 行）ので、480 にした。
  // 480 では、一覧の「API の設計メモ」の行の下が 2px、タグの「# api」の行の下が 4px 隠れる（字は掛からない。絵を見て確かめた）
  { name: 'jade-wide', theme: THEMES.jade, size: [1320, 570] },
  { name: 'jade-wide-s', theme: THEMES.jade, size: [1320, 480] },
  // スマホ幅のページ用（幅 440 の窓。サイドバーは畳む）
  { name: 'jade-find-phone', theme: THEMES.jade, find: '手順', size: [440, 560], collapse: true },
  { name: 'jade-tall', theme: THEMES.jade, size: [1000, 920] },
  { name: 'jade-diagram-tall', theme: THEMES.jade, memo: 'デプロイの流れ', size: [1000, 920] },
  { name: 'jade-find', theme: THEMES.jade, find: '手順', size: [660, 640], collapse: true },
  { name: 'jade-links', theme: THEMES.jade, memo: 'デプロイの流れ', panel: true },
  // C 案（テーマ「Solarized Osaka」）。最初の 1 画面の右の枠（幅 1440px で 960×812）に形を合わせた 1 枚。
  // 幅を 1090 にすると、本文の 1 行目の後ろのタグ（#手順）が、次の行に落ちない
  { name: 'osaka-hero', theme: THEMES.osaka, size: [1090, 922] },
  { name: 'osaka-vars', theme: THEMES.osaka, vars: ['backup', 'app'] },
  // C 案のスマホ幅の、探す窓の絵: 幅 790px の窓で撮る（探す窓は、窓の幅 − 360px で 430px。下の案内が 1 行に入る）
  { name: 'osaka-find-narrow', theme: THEMES.osaka, find: '手順', size: [790, 640], collapse: true },
  // C 案「図解」の図 1（1130×889。本文は表の後、一覧は 14 行目の後、タグの欄は 7 行目の後で切れる高さ）と、
  // 一覧は 332px に広げる（ふつうのブラウザーでは、一覧の右に 12px のスクロールバーが出る。320px 以下だと、
  // メモの名前「2026-11 接続エラーの振り返り」が「…」で切れる。CDP_SCROLLBARS=1 で測る）。
  // 窓の幅は 1130px にする。本文の幅が 677px 残る（667px より狭いと、表の中身「/backup/prod」が 2 行に折れる）。
  // 「やってみる」を押した後の画面。実物を読み込まない画面（狭い画面・タッチの画面）では、この絵に替える
  { name: 'osaka-fig', theme: THEMES.osaka, size: [1130, 889], side: 332 },
  { name: 'osaka-fig-find', theme: THEMES.osaka, find: '手順', size: [1130, 889], side: 332 },
  { name: 'osaka-fig-cursor', theme: THEMES.osaka, size: [1130, 889], side: 332, keepFocus: true,
    run: CLICK_H2 },
  { name: 'osaka-fig-panel', theme: THEMES.osaka, size: [1130, 889], side: 332, run: `document.querySelector('#btn-info').click()` },
  { name: 'osaka-fig-vars', theme: THEMES.osaka, vars: ['backup', 'app'], size: [1130, 889], side: 332 },
  { name: 'osaka-fig-diagram', theme: THEMES.osaka, memo: 'デプロイの流れ', size: [1130, 889], side: 332 },
  { name: 'osaka-fig-tag', theme: THEMES.osaka, size: [1130, 889], side: 332,
    run: `[...document.querySelectorAll('#tagpane-body .tag-row')].find((e) => /infra/.test(e.innerText)).click()` },
  { name: 'osaka-fig-settings', theme: THEMES.osaka, size: [1130, 889], side: 332, run: `document.querySelector('#btn-settings').click()` },
  // C 案の図 2 の窓: 幅 880px の窓で撮る。変数付きコピーの窓は、窓の幅の 92%（640px まで）。実物の窓は、幅 760px より狭くならない
  // （Electron 版 main/window.js 39 行）ので、実物の変数の窓は、いつも 640px。前は、幅 560px・440px の窓で撮っていた（実物では取れない幅）
  { name: 'osaka-vars-880', theme: THEMES.osaka, vars: ['backup', 'app'], size: [880, 664], collapse: true },
  // C 案のスマホ幅の図 3: A 案の細部と同じ窓（幅 1160px。本文の欄が 705px）。横に送るときの切れ目の場所が、A 案と同じになる
  { name: 'osaka-diagram-mid', theme: THEMES.osaka, memo: 'デプロイの流れ', size: [1160, 889], side: 332 },
  // C 案の図 3: 本文の欄が、図 2 と同じ幅（920px）になる窓。図 1・図 2 と、右の端がそろう
  { name: 'osaka-diagram-wide', theme: THEMES.osaka, memo: 'デプロイの流れ', size: [1348, 889], side: 332 },
  // C 案のスマホ幅の図 2: サイドバーを開いたままの、幅の狭い窓（一覧は 9 行目、タグの欄は 4 行目の後で切れる高さ）
  { name: 'osaka-side', theme: THEMES.osaka, size: [440, 656] },
  // C 案のスマホ幅の図 1: サイドバーを畳んだ、幅の狭い窓。コードブロックの後（表の手前）で切れる高さ
  { name: 'osaka-phone-fig', theme: THEMES.osaka, size: [440, 790], collapse: true },
  // B 案「対照」の行の絵。見出しにカーソルを入れた所（幅 1000 と、スマホ幅）と、スマホ幅でコードブロックと表まで入る縦に長い窓
  { name: 'jade-cursor', theme: THEMES.jade, size: [1000, 920], keepFocus: true, run: CLICK_H2 },
  { name: 'jade-cursor-phone', theme: THEMES.jade, size: [440, 760], collapse: true, keepFocus: true, run: CLICK_H2 },
  { name: 'jade-phone-tall', theme: THEMES.jade, size: [440, 1180], collapse: true },
  // 変数付きコピーの窓。コードブロックのコピーのボタンを押し、空いている欄に例の値を入れる
  { name: 'jade-vars', theme: THEMES.jade, vars: ['backup', 'app'] },
  // 間の幅（761〜1000px）の図。広い窓の絵を縮めると字が読めないので、小さい窓で撮る
  { name: 'ledger-mid', theme: THEMES.ledger, size: [780, 540] },
  { name: 'jade-mid', theme: THEMES.jade, size: [820, 441] },
  // B 案の最初の 1 画面: 端末の窓の右に並べる Jade の窓。幅 940 だと、コールアウトの文が 1 行に収まる（870 では 2 行に折れる）。
  // 高さ 570 で、本文はチェックリストの 2 行目の後、一覧は「infra」の後、タグの欄は「# ci」の後で切れる。
  // 一覧とタグの欄は、高さを分け合って伸び縮みする。3 つの欄がどれも行の切れ目で終わる高さは、限られる
  { name: 'jade-pair', theme: THEMES.jade, size: [940, 570] },
  // 同じ窓の、背の低い画面（高さ 880px 未満）用。高さ 484 で、本文は見出し「手順」の後（空の行）、一覧は「API の設計メモ」の後で切れる。
  // タグの欄は「# api」の行の下が 3px 隠れる（字は掛からない。絵を見て確かめた）。高さ 480〜520 を 2px 刻みに測って決めた。
  // 前は 404 で撮っていた。実物の窓は、高さ 480px より低くならない（Electron 版 main/window.js 40 行）。
  // 484 なら、幅 1440px・高さ 800px の画面でも、窓の下の端が最初の 1 画面に入る（492 では 8px はみ出す）
  { name: 'jade-pair-s', theme: THEMES.jade, size: [940, 484] },
  // A 案の図 1: 紙の中に置く大きさ（幅 1200px）のまま撮る。一覧は 368px に広げる。
  // 幅は、スクロールバーの出る、ふつうのブラウザーで決める（CDP_SCROLLBARS=1 で測る。この道具は、スクロールバーを隠して撮る）。
  // ふつうのブラウザーでは、一覧の右に 12px のスクロールバーが出る。一覧が 362px より狭いと、メモの名前
  // 「2026-11 接続エラーの振り返り」が「…」で切れる。本文が 700px より狭いと、1 行目の後ろのタグ「#手順」が次の行に落ち、表の中身も折れる。
  // 1200px・368px なら、ふつうのブラウザーで本文が 709px 残る。
  // 高さ 708 で、本文はコードブロックの後、一覧は「DB のバックアップ手順」の後、タグの欄は「# db」の後で切れる
  { name: 'ledger-plate', theme: THEMES.ledger, size: [1200, 708], side: 368 },
  // A 案の図 1 を、テーマの札で替えるための絵。ledger-plate・ledger-mid と同じ大きさで、ほかの 6 つのテーマを撮る
  ...Object.entries(THEMES).filter(([k]) => k !== 'ledger').flatMap(([k, theme]) => [
    { name: `${k}-plate`, theme, size: [1200, 708], side: 368 },
    { name: `${k}-plate-mid`, theme, size: [780, 540] },
  ]),
  // A 案「カタログ」の最初の 1 画面: 左の欄（幅 880px）に置く大きさのまま撮る。一覧は 368px（Ledger でも、メモの名前が切れない幅）。
  // 高さ 664 は、「Dark」で、本文・一覧・タグの欄がどれも字の途中で切れない値（584〜664 を 2px 刻みに測った。612 では、一覧とタグの行が途中で切れた）。
  // 「Ledger」では、タグの行「# db」の下が 3px 切れる。
  // thumb: 同じ画面を縮めた、色違いの見本（幅 118px の欄に、2 倍の細かさで置く。880 × 1.5 × 0.18 = 238px）
  ...Object.entries(THEMES).map(([k, theme]) => ({ name: `${k}-cat`, theme, size: [880, 664], side: 368, thumb: 0.18 })),
  // A 案「カタログ」の細部 4 枚（テーマ「Dark」。7 回目の審査: 後半が字の表ばかり。細部の流れ図の右が切れている）。
  // 図と数式: 本文の欄が 705px になる窓（幅 1160px）。流れ図の全体が、幅 738px の切り抜きに入る（幅 1348px の窓の絵では、「本番に出す」が切れた）
  { name: 'dark-diagram-mid', theme: THEMES.dark, memo: 'デプロイの流れ', size: [1160, 889], side: 332 },
  // 探す窓: Ctrl+P を押した所（メモの全部と、打ち方の案内が出る）。探す窓の幅は、窓の幅 − 360px（幅 880px で 520px）。
  // 狭い画面には、幅 790px の窓で撮った物（探す窓は 430px）を、縮めて置く。実物の窓の最小の幅（760px。Electron 版 main/window.js 39 行）では、
  // 下の案内が 1 字だけ次の行に折れる（「…すべてのメモの見出／し」）
  { name: 'dark-palette', theme: THEMES.dark, palette: true, size: [880, 664], collapse: true },
  { name: 'dark-palette-phone', theme: THEMES.dark, palette: true, size: [790, 664], collapse: true },
  // 情報パネル: 一覧を 326px にした、幅 920px の窓。本文の欄（348px）と情報パネル（202px）で、550px。
  // 前は、一覧 258px（切り抜き 618px）で撮っていた。細部の上の段と下の段で、列の境目がずれた（8 回目の審査）ので、右の列の幅（550px）に合わせた
  { name: 'dark-panel', theme: THEMES.dark, panel: true, size: [920, 700], side: 326 },
  // 変数の窓: 窓の幅で大きさが決まる部品なので、実物で取れる幅の窓で撮る（実物の窓は、幅 760px より狭くならない。Electron 版 main/window.js 39 行）
  { name: 'dark-vars-880', theme: THEMES.dark, vars: ['backup', 'app'], size: [880, 664], collapse: true },
];

const want = process.argv.slice(2);
const list = want.length ? SHOTS.filter((s) => want.includes(s.name)) : SHOTS;
const browser = await launch();
let failed = 0;
try {
  for (const s of list) {
    const page = await browser.page();
    try {
      const [w, h] = s.size || (s.panel ? [1480, 860] : [1280, 800]);
      await page.size(w, h, { dpr: 1.5 });
      await page.goto(`${BASE}/demo/app/index.html?theme=dark`, { wait: 2500 });
      // 設定の画面と同じ道（prefs.js の setPref）でテーマを替える。形は、テーマが決める（帳面）か、既定（窓枠）のまま
      await page.eval(`import('./prefs.js').then((m) => { m.setPref('theme', ${JSON.stringify(s.theme)}); })`);
      // 一覧の幅。アプリが仕切りを引いたときに書くのと同じ変数（list.js の setSideWidth）
      if (s.side) await page.eval(`document.documentElement.style.setProperty('--side-w', '${s.side}px')`);
      if (s.collapse) {
        // ボタンを押すとフォーカスがボタンに移り、次の Ctrl+P が効かない。アプリのキー（Ctrl+Shift+B）で畳む
        await page.cmd('Input.dispatchKeyEvent', { type: 'keyDown', modifiers: 10, key: 'B', code: 'KeyB', windowsVirtualKeyCode: 66 });
        await page.cmd('Input.dispatchKeyEvent', { type: 'keyUp', modifiers: 10, key: 'B', code: 'KeyB', windowsVirtualKeyCode: 66 });
        await sleep(600);
      }
      if (s.memo || s.find || s.palette) {
        await page.cmd('Input.dispatchKeyEvent', { type: 'keyDown', modifiers: 2, key: 'p', code: 'KeyP', windowsVirtualKeyCode: 80 });
        await page.cmd('Input.dispatchKeyEvent', { type: 'keyUp', modifiers: 2, key: 'p', code: 'KeyP', windowsVirtualKeyCode: 80 });
        await sleep(500);
        // Ctrl+P をアプリが受けていなければ（起動が遅れたときなど）、ここで止める。受けていないと、探す窓の無い絵が、そのまま書き出される
        // （2026-12-08、osaka-fig-find が osaka-fig と同じ絵になり、次の 1 枚で止まった）
        const focus = await page.eval(`(document.activeElement && document.activeElement.id) || ''`);
        if (focus !== 'cmd-input') throw new Error('Ctrl+P が効いていない（フォーカスのある部品: ' + (focus || 'なし') + '）');
        if (!s.palette) await page.cmd('Input.insertText', { text: s.memo || s.find });
        await sleep(700);
      }
      if (s.memo) {
        await page.key('Enter', 'Enter', 13);
        await sleep(4500); // Mermaid の図が描かれるのを待つ
      }
      if (s.panel) await page.eval(`import('./infopanel.js').then((m) => m.toggleInfoPanel && m.toggleInfoPanel())`);
      if (s.run) await page.eval(s.run);
      await sleep(800);
      let extra = '';
      if (s.vars) {
        // 窓が開くと、最初の空いている欄にカーソルが入る。値を打ち、Tab で次の欄へ移る
        await page.click('.cm-copy');
        await sleep(700);
        for (const [i, v] of s.vars.entries()) {
          if (i) await page.key('Tab', 'Tab', 9);
          await page.cmd('Input.insertText', { text: v });
          await sleep(200);
        }
        await sleep(400);
        // 切り抜く場所（窓の外枠）を出す
        extra = await page.eval(`(() => { const d = document.querySelector('#vars-dialog'); if (!d) return ' 窓が無い'; const b = d.getBoundingClientRect(); return ' 窓=' + [b.x, b.y, b.width, b.height].map(Math.round).join(','); })()`);
      }
      // メモを開いただけの絵では、本文のカーソル（点滅する縦線）が写らないよう、フォーカスを外す
      if (!s.find && !s.palette && !s.vars && !s.keepFocus) await page.eval(`document.activeElement && document.activeElement.blur()`);
      await sleep(150);
      const state = await page.eval(`({ theme: document.documentElement.dataset.theme, shape: document.documentElement.dataset.shape, title: document.querySelector('.e-title')?.innerText || '' })`);
      if (process.env.APPSHOTS_RECTS) {
        extra += ' ' + await page.eval(`(() => { const r = (q) => { const e = document.querySelector(q); if (!e) return q + '=-'; const b = e.getBoundingClientRect(); return q + '=' + [b.x, b.y, b.width, b.height].map(Math.round).join(','); }; return ['#cmd-crumb', '#cmd-input', '#cmd-list', 'main#main', '#btn-info', '.cm-copy', '.cm-h2', '.cm-table-view', 'ul#list', '#statuspane', '#tagpane-body', '#btn-settings', '.e-scroll', '#vars-dialog', '#settings-dialog', '#infopanel', '.cm-mermaid', '#rail', '#sidebar', '.cm-content'].map(r).join(' '); })()`);
      }
      await page.shot(path.join(out, `${s.name}.png`));
      // 色違いの見本: 同じ画面を縮めて、もう 1 枚書き出す
      if (s.thumb) await page.shot(path.join(out, `${s.name}-thumb.png`), { scale: s.thumb });
      console.log(`ok   ${s.name}  ${JSON.stringify(state)}${extra}`);
    } catch (e) {
      failed++;
      console.log(`fail ${s.name}  ${e.message}`);
    } finally {
      await page.close().catch(() => {});
    }
  }
} finally {
  await browser.close();
}
process.exit(failed ? 1 : 0);
