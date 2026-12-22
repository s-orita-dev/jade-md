// 動く画面（[data-live] の箱に重ねる iframe）が起動した時に、外のページのフォーカスと送った量を変えないか、Tab で動く画面を通り抜けられるかを
// 調べる。どれかが外れれば、終了コード 1。
// 動く画面の HTML（/demo/<印>/app/index.html）の読み込みを止めておき、その間に人の手を入れてから通す（いつ起動しても同じ順になる）:
//   起動     … 2500px まで送ってから、動く画面を起動させる。送っただけ（フォーカスが無い）と、Tab でページの初めの部品に入ってからの 2 通り。
//              起動した後も、フォーカスと送った量が変わらないか。続けてスペースを押して、ページが下へ送られるか（キーが動く画面に入らないか）
//   読み直し … 開き直したページで、「試す」の行のボタン（.try）を Enter で押した後、「初めの画面に戻す」（#reset）を Enter で押す。読み直しを
//              止めている間に 2000px まで送り、通す。動く画面がまた出た後も、iframe にフォーカスが無く、送った量が変わらないか
//              （.try と #reset が無いページは飛ばす）
//   Tab      … 開き直したページで、体験版の前の入手のボタン（.first .btn）から Tab を押し続け、動く画面に入った後、外のページへ出られるか（WCAG 2.1.2）。
//              Tab が同じ所から動かなければ（本文の字下げに取られた）、Esc の後の Tab で抜ける（CodeMirror 6 の抜け方）。Esc が要る時は、
//              最初の節（#fig）にその案内（「Esc」の字）が無ければ落ちる。Esc でも抜けなければ落ちる
//              （2026-12-08、本文で Tab を押すたびに字下げ（2 字）が入り、外へ出なかった。Esc の後の Tab なら抜けて、チェックボックスと
//              コピーのボタンを通って外のページへ出たが、ページに案内が無かった）
// きっかけ: 2026-12-08、動く画面が起動する時に、外のページのフォーカスを取った（検索欄の autofocus と、本文へのフォーカス）。体験版の外まで
// 送っていた人は、0.9 秒で体験版まで戻された（2500 → 0。外のページにフォーカスが無い時だけ autofocus が効く）。Tab で部品に入っていた人も、
// フォーカスを動く画面に取られ、スペースが動く画面の本文に入った（ページは 2500 → 289）。demo-rust-look の会話の知らせを、本物のページで測った。
// ページの側の iframe に inert を付けても止まらない（Edge 158。inert・visibility: hidden・opacity: 0 の iframe でも、中の autofocus と
// focus() が外のフォーカスを取り、ページを送る。止まるのは display: none だけ）。動く画面の側が、埋め込まれた時に自分からフォーカスを取らないこと
// 使い方: node livefocus.mjs <cdp.mjs> <名前（site。url.mjs）…>
import { pathToFileURL } from 'node:url';
import { pageUrl } from './url.mjs';
const [cdp, ...names] = process.argv.slice(2);
if (!cdp || !names.length) { console.error('使い方: node livefocus.mjs <cdp.mjs> <名前…>'); process.exit(2); }
const { launch, sleep } = await import(pathToFileURL(cdp).href);

// 外のページのフォーカスの場所（iframe なら iframe）と、送った量と、動く画面が出ているか
const state = `(() => {
  const a = document.activeElement;
  const focus = !a || a === document.body ? 'body' : a.tagName === 'IFRAME' ? 'iframe' : a.tagName.toLowerCase() + (a.id ? '#' + a.id : '') + '「' + (a.textContent || '').trim().slice(0, 10) + '」';
  return { focus, y: Math.round(scrollY), live: [...document.querySelectorAll('[data-live]')].some((b) => b.classList.contains('is-live')) };
})()`;
const say = (s) => `${s.focus} y ${s.y}`;
// フォーカスの場所を、iframe の中まで（「iframe › 中の要素」）。Tab の行き先を追う。名前の後に要素ごとの番号を付ける
// （チェックボックスやコピーのボタンは、同じ名前が並ぶ。名前だけだと、次へ進んだのに「動かない」と見ていた）
const where = `(() => {
  const name = (e) => {
    if (!e) return 'null';
    if (!e.__livefocus) e.__livefocus = window.__livefocusN = (window.__livefocusN || 0) + 1;
    return e.tagName.toLowerCase() + (e.id ? '#' + e.id : '') + (typeof e.className === 'string' && e.className ? '.' + e.className.trim().split(/\\s+/)[0] : '') + '·' + e.__livefocus;
  };
  const a = document.activeElement;
  return a && a.tagName === 'IFRAME' ? 'iframe › ' + name(a.contentDocument && a.contentDocument.activeElement) : name(a);
})()`;
// 文字の出るキー（Enter・スペース）は、text を付けて送る（付けないと、ボタンを押す・ページを送る、が起きない）
const press = async (p, key, code, vk, text) => {
  await p.cmd('Input.dispatchKeyEvent', { type: 'keyDown', key, code, windowsVirtualKeyCode: vk, text });
  await p.cmd('Input.dispatchKeyEvent', { type: 'keyUp', key, code, windowsVirtualKeyCode: vk });
};
// 式が真になるまで待つ（ms まで）。なれば true
const until = async (p, expr, ms = 15000) => {
  for (let t = 0; t < ms / 100; t++) { if (await p.eval(expr)) return true; await sleep(100); }
  return false;
};
const isLive = `[...document.querySelectorAll('[data-live]')].some((b) => b.classList.contains('is-live'))`;

const b = await launch();
// 新しいページを開く。動く画面の HTML（読み直しも）の読み込みは止めて、止めた順に held に入れる。
// 場面ごとに開き直す（前の場面でキーが動く画面に入ると、図の「触った」印が残り、次の場面の「試す」が先に読み直しをする）
const open = async (n) => {
  const p = await b.page();
  await p.size(1440, 900, { dpr: 1 });
  const held = [];
  const off = p.on('Fetch.requestPaused', (e) => held.push(e.requestId));
  await p.cmd('Fetch.enable', { patterns: [{ urlPattern: '*/demo/*/app/index.html*', requestStage: 'Request' }] });
  // 止めた iframe の分、ページの load が来ないので、短く待って先へ進む
  // 畳んだ節を全部開いた形（?open）で開く。閉じた形はページが短く（幅 1440px で 1,700px ほど）、2500px まで送れない（2026-12-11）
  await p.goto(await pageUrl(n, { still: false, open: true }), { wait: 0, timeout: 3000 });
  return {
    p,
    release: async () => { for (const id of held.splice(0)) await p.cmd('Fetch.continueRequest', { requestId: id }); },
    // 動く画面の読み込みが止まるまで待つ（ms まで）。止まれば true
    waitHeld: async (ms) => { for (let t = 0; t < ms / 100 && !held.length; t++) await sleep(100); return held.length > 0; },
    close: async () => { await p.cmd('Fetch.disable'); off(); await p.close(); },
  };
};
let bad = 0;
try {
  for (const n of names) {
    const errs = [];
    const notes = [];

    // 起動（送っただけ・Tab で入ってから）
    for (const tab of [false, true]) {
      const at = tab ? '起動（Tab）' : '起動';
      const { p, release, waitHeld, close } = await open(n);
      if (!(await waitHeld(15000))) errs.push(`${at}: 動く画面の読み込みが見つからない`);
      if (tab) await p.key('Tab', 'Tab', 9);
      await p.eval(`scrollTo({ top: 2500, behavior: 'instant' })`);
      const s0 = await p.eval(state);
      await release();
      if (!(await until(p, isLive))) errs.push(`${at}: 動く画面が出ない`);
      await sleep(1500);
      const s1 = await p.eval(state);
      if (s1.focus !== s0.focus) errs.push(`${at}: フォーカスが ${s0.focus} から ${s1.focus} へ移った`);
      if (Math.abs(s1.y - s0.y) > 2) errs.push(`${at}: ページが y ${s0.y} から ${s1.y} へ動いた`);
      await press(p, ' ', 'Space', 32, ' ');
      await sleep(800);
      const s2 = await p.eval(state);
      if (s2.y <= s1.y) errs.push(`${at}: スペースでページが下へ送られない（y ${s1.y} → ${s2.y}。キーが動く画面に入った）`);
      notes.push(`${at}: ${say(s0)} → ${say(s1)}、スペースで y ${s2.y}`);
      await close();
    }

    // 読み直し
    {
      const { p, release, waitHeld, close } = await open(n);
      if (!(await waitHeld(15000))) errs.push('読み直し: 動く画面の読み込みが見つからない');
      await release();
      if (!(await until(p, isLive))) errs.push('読み直し: 動く画面が出ない');
      await sleep(1500);
      if (!(await p.eval(`!!document.querySelector('.try') && !!document.querySelector('#reset')`))) notes.push('読み直し: .try と #reset が無いので飛ばす');
      else {
        await p.eval(`scrollTo({ top: 0, behavior: 'instant' })`);
        await p.eval(`[...document.querySelectorAll('.try')].find((e) => e.offsetParent).focus({ preventScroll: true })`);
        await press(p, 'Enter', 'Enter', 13, '\r');
        // 押した操作が済む（動く画面の本文にフォーカスが入る）のと、右の端のボタンが「初めの画面に戻す」になるのを待つ。
        // offsetParent は visibility: hidden でも在るので、待っていなかった。2026-12-12 に字が替わる 1 つのボタンにした後、操作が済む前に
        // 「初めの画面に戻す」を押し、操作のフォーカスが後から iframe へ入って落ちた（押す前に済むのを待つのが、見る人の順）
        if (!(await until(p, `document.querySelector('#reset').innerText.trim() === '初めの画面に戻す' && document.activeElement.tagName === 'IFRAME'`, 10000))) errs.push('読み直し: 「試す」を押しても、操作が済まないか、「初めの画面に戻す」が出ない');
        else {
          // なめらかに送る途中で下の scrollTo が重なると、送る量が足されて 2 倍動く。フォーカスでは送らない
          await p.eval(`document.querySelector('#reset').focus({ preventScroll: true })`);
          await press(p, 'Enter', 'Enter', 13, '\r');
          if (!(await waitHeld(10000))) errs.push('読み直し: 動く画面の読み直しが見つからない');
          await p.eval(`scrollTo({ top: 2000, behavior: 'instant' })`);
          const s3 = await p.eval(state);
          await release();
          if (!(await until(p, isLive))) errs.push('読み直し: 動く画面がまた出ない');
          await sleep(1500);
          const s4 = await p.eval(state);
          if (s4.focus === 'iframe') errs.push(`読み直し: フォーカスが ${s3.focus} から iframe へ移った`);
          if (Math.abs(s4.y - s3.y) > 2) errs.push(`読み直し: ページが y ${s3.y} から ${s4.y} へ動いた`);
          notes.push(`読み直し: ${say(s3)} → ${say(s4)}`);
        }
      }
      await close();
    }

    // Tab（動く画面を通り抜けられるか）
    {
      const { p, release, waitHeld, close } = await open(n);
      if (!(await waitHeld(15000))) errs.push('Tab: 動く画面の読み込みが見つからない');
      await release();
      if (!(await until(p, isLive))) errs.push('Tab: 動く画面が出ない');
      await sleep(1500);
      if (!(await p.eval(`!!document.querySelector('.first .btn')`))) notes.push('Tab: 入手のボタンが無いので飛ばす');
      else {
        await p.eval(`document.querySelector('.first .btn').focus()`);
        let inside = false, out = false, esc = 0, prev = '', stuck = '';
        for (let i = 0; i < 80 && !out && !stuck; i++) {
          await press(p, 'Tab', 'Tab', 9);
          await sleep(100);
          const s = await p.eval(where);
          if (s.startsWith('iframe')) {
            inside = true;
            if (s === prev) {
              // Tab が動かない。Esc の後の Tab で抜けるかを見る
              esc++;
              await press(p, 'Escape', 'Escape', 27);
              await press(p, 'Tab', 'Tab', 9);
              await sleep(100);
              const t = await p.eval(where);
              if (t === s) stuck = s;
              prev = t;
              if (!t.startsWith('iframe')) out = true;
              continue;
            }
          } else if (inside) out = true;
          prev = s;
        }
        const hint = await p.eval(`/Esc/.test(document.querySelector('#fig') ? document.querySelector('#fig').textContent : '')`);
        if (!inside) errs.push('Tab: 80 回押しても、動く画面に入らない');
        else if (stuck) errs.push(`Tab: ${stuck} から、Tab でも Esc の後の Tab でも出られない`);
        else if (!out) errs.push('Tab: 80 回押しても、動く画面から外へ出ない');
        else if (esc && !hint) errs.push(`Tab: 動く画面の本文で Tab が字下げに取られ、Esc の後の Tab でないと出られない（${esc} 回）。体験版にその案内が無い`);
        notes.push(`Tab: ${!inside ? '入らない' : out ? (esc ? `Esc ${esc} 回で外へ出た` : '外へ出た') : '出ない'}`);
      }
      await close();
    }

    if (errs.length) bad++;
    console.log(`${errs.length ? 'NG' : 'ok'} ${n}  ${notes.join('  ')}` + (errs.length ? '\n   ' + errs.join('\n   ') : ''));
  }
} finally { await b.close(); }
console.log(bad ? `動く画面のフォーカスの確かめで落ちたページ: ${bad}` : '動く画面は、外のページのフォーカスと送った量を変えず、Tab で通り抜けられます');
process.exit(bad ? 1 : 0);
