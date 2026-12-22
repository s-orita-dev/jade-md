// Electron 版 Jade を隠したウィンドウで起動し、場面ごとに、画面に出ている文字を JSON に書く（字の突き合わせの道具。README.md）。
//   起動と操作は Electron 版の E2E の道具（<Jade>/test/e2e/lib.js）。設定は一時フォルダで、%APPDATA%\Jade には触れない。
//   Electron 版のリポジトリは読むだけ。
// 使い方: node electron.cjs <Jade> <jade-rs> <out.json>
const fs = require('fs');
const path = require('path');
const { stampTimes, readTree, W, H, SCALE } = require('./common.cjs');
const [jade, repo, out] = process.argv.slice(2);

// ---- 画面の中で動かす: 見えている物を集める ----
function collect() {
  const vw = innerWidth;
  const vh = innerHeight;
  // 透明（乗せたときだけ出す表のコピーの印など）は、見えていない
  const seen = (el, cs) => {
    if (cs.visibility === 'hidden' || cs.display === 'none') return false;
    for (let e = el; e; e = e.parentElement) if (parseFloat(getComputedStyle(e).opacity) < 0.01) return false;
    return !/rgba\([^)]*,\s*0\)/.test(cs.color);
  };
  const where = (el) => {
    const parts = [];
    for (let e = el, i = 0; e && e !== document.body && i < 4; e = e.parentElement, i++) {
      const cls = typeof e.className === 'string' && e.className ? '.' + e.className.trim().split(/\s+/).slice(0, 2).join('.') : '';
      parts.unshift(e.tagName.toLowerCase() + (e.id ? '#' + e.id : '') + cls);
    }
    return parts.join(' > ');
  };
  // 枠の真ん中で、上に別の物が重なっていないか（重なっていれば見えていない）
  const onTop = (el, rect) => {
    const cx = rect.left + rect.width / 2;
    const cy = rect.top + rect.height / 2;
    if (cx < 0 || cy < 0 || cx > vw || cy > vh) return false;
    const hit = document.elementFromPoint(cx, cy);
    return !!hit && (hit === el || el.contains(hit) || hit.contains(el));
  };
  const texts = [];
  const pushText = (el, rect, text, cs) => {
    if (rect.width && rect.height && seen(el, cs) && onTop(el, rect)) texts.push({ text: text.trim(), where: where(el) });
  };
  const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
  let n;
  while ((n = walker.nextNode())) {
    if (!n.nodeValue.trim()) continue;
    const el = n.parentElement;
    if (!el) continue;
    const cs = getComputedStyle(el);
    // 折り返した text node は、字ごとに枠を測って行に分け、見えている行の文字をつなぐ（折り返しの場所は、両方の版で違ってよい）
    const r = document.createRange();
    const lines = [];
    const s = n.nodeValue;
    for (let i = 0; i < s.length; i++) {
      r.setStart(n, i);
      r.setEnd(n, i + 1);
      const b = r.getBoundingClientRect();
      if (!b.width && !b.height) continue;
      let line = lines.find((l) => Math.abs(l.top - b.top) <= 2);
      if (!line) lines.push((line = { top: b.top, left: b.left, right: b.right, bottom: b.bottom, text: '' }));
      line.left = Math.min(line.left, b.left);
      line.right = Math.max(line.right, b.right);
      line.bottom = Math.max(line.bottom, b.bottom);
      line.text += s[i];
    }
    const shown = lines.filter((l) => l.text.trim() && onTop(el, { left: l.left, top: l.top, width: l.right - l.left, height: l.bottom - l.top }));
    if (shown.length && seen(el, cs)) texts.push({ text: shown.map((l) => l.text).join('').trim(), where: where(el) });
  }
  // 入力欄（値か、空なら薄い案内の字）
  for (const el of document.querySelectorAll('input, textarea')) {
    if (['checkbox', 'range', 'color', 'radio'].includes(el.type)) continue;
    const rect = el.getBoundingClientRect();
    if (el.value) pushText(el, rect, el.value, getComputedStyle(el));
    else if (el.placeholder) pushText(el, rect, el.placeholder, getComputedStyle(el, '::placeholder'));
  }
  // 選択欄（今選んでいる物の名前）
  for (const el of document.querySelectorAll('select')) {
    if (el.selectedOptions[0]) pushText(el, el.getBoundingClientRect(), el.selectedOptions[0].text, getComputedStyle(el));
  }
  const all = [...document.body.querySelectorAll('*')];
  // CSS の飾りで出す字（::before・::after の content。窓枠の線の上の名前など）。場所は要素の枠（飾りの枠は読めない）
  for (const el of all) {
    const rect = el.getBoundingClientRect();
    if (!rect.width || !rect.height) continue;
    for (const pseudo of ['::before', '::after']) {
      const cs = getComputedStyle(el, pseudo);
      const content = cs.content;
      if (!content || content === 'none' || content === 'normal') continue;
      const m = content.match(/^"(.*)"$/s);
      if (!m || !m[1].trim()) continue;
      const elCs = getComputedStyle(el);
      if (elCs.display === 'none' || elCs.visibility === 'hidden') continue;
      pushText(el, rect, m[1], cs);
    }
  }
  return { texts };
}

async function main() {
  const { App, sleep } = require(path.join(jade, 'test', 'e2e', 'lib.js'));
  const files = readTree(path.join(repo, 'tools', 'visual', 'vault'));
  const steps = JSON.parse(fs.readFileSync(path.join(__dirname, 'scenes.json'), 'utf8')).steps;
  const app = await App.launch({
    files,
    prefs: { theme: 'light', windowGlass: false },
    beforeStart: (a) => stampTimes(a.vault),
    args: [`--force-device-scale-factor=${SCALE}`],
  });
  const scenes = {};
  // セレクタの要素の真ん中を右クリックする（lib.js の click は左だけ）
  const rclick = async (selector) => {
    const pos = await app.waitFor((sel) => {
      const el = document.querySelector(sel);
      if (!el) return null;
      el.scrollIntoView({ block: 'center' });
      const b = el.getBoundingClientRect();
      return b.width && b.height ? [b.x + b.width / 2, b.y + b.height / 2] : null;
    }, { message: `${selector} が見つかりません` }, selector);
    const [x, y] = pos;
    await app.cdp.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x, y });
    await app.cdp.send('Input.dispatchMouseEvent', { type: 'mousePressed', x, y, button: 'right', clickCount: 1 });
    await app.cdp.send('Input.dispatchMouseEvent', { type: 'mouseReleased', x, y, button: 'right', clickCount: 1 });
  };
  // 状態を待つ（scenes.json の until。待てなければ落とす: 場面を撮り損ねて、黙って通らないように）
  const UNTIL = {
    quick: () => !document.getElementById('cmd-input').hidden,
    settings: () => !!document.getElementById('settings-dialog').open,
    closed: () => document.getElementById('cmd-input').hidden && !document.querySelector('dialog[open]') && document.getElementById('ctxmenu').hidden,
    menu: () => !document.getElementById('ctxmenu').hidden,
    notice: () => !!document.querySelector('#toast .toast-item'),
    split: () => document.querySelectorAll('#panes > .pane, #panes section.pane').length >= 2,
    history: () => !!document.getElementById('history-dialog').open,
  };
  const until = async (name) => {
    if (name.startsWith('memo:')) {
      const title = name.slice(5);
      return app.waitFor((t) => document.querySelector('.pane.active .e-title')?.value === t, { timeout: 10000, message: `「${title}」が開きません` }, title);
    }
    const fn = UNTIL[name];
    if (!fn) throw new Error(`知らない until「${name}」`);
    await app.waitFor(fn, { timeout: 10000, message: `状態「${name}」になりません` });
  };
  try {
    await app.cdp.send('Emulation.setDeviceMetricsOverride', { width: W, height: H, deviceScaleFactor: SCALE, mobile: false });
    await app.run(() => {
      const st = document.createElement('style');
      // 設定の箱とパレットの一覧は高さに上限があり、下の項目は送らないと見えない。全部を集めるため、上限を外す
      //   （外す前は、設定の中ほどの項目を集め損ね、jade-rs の文言を変えても落ちなかった）。見本の欄は、項目に重ならないように下へ置く
      st.textContent = `*, *::before, *::after { animation: none !important; transition: none !important; }
        #settings-dialog { height: auto !important; max-height: none !important; }
        #settings-dialog .pref-preview { position: static !important; }
        #cmd-list { max-height: none !important; }`;
      document.head.append(st);
    });
    for (const s of steps) {
      if (s.app && s.app !== 'electron') continue;
      if (s.wait) await sleep(s.wait);
      else if (s.until) await until(s.until);
      else if (s.key) await app.key(s.key);
      else if (s.text) await app.type(s.text);
      else if (s.command) await app.command(s.command);
      else if (s.page) await app.click(`#settings-nav [data-pane="${s.page}"]`);
      else if (s.rclickMemo) await rclick(`#list li.memo[data-id="${await app.memoId(s.rclickMemo)}"]`);
      else if (s.setDoc != null) await app.setDoc(s.setDoc);
      else if (s.click) await app.click(s.click);
      else if (s.shot) {
        // マウスは、どの物にも乗らない所へ（乗せたときの色を、ふだんの色と取り違えないため）
        await app.cdp.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: 2, y: Math.floor(H / 2) });
        await app.run(async () => {
          await document.fonts.ready;
          await new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)));
        });
        const { texts } = await app.run(collect);
        // 設定の「アプリのデータの保存先」に出る一時フォルダは、回すたびに名前が変わる
        scenes[s.shot] = { texts: texts.map((t) => ({ ...t, text: t.text.replace(/\S*jade-e2e-\w+/, '<一時フォルダ>') })) };
      }
    }
    if (app.errors.length) console.error(`画面側のエラー: ${app.errors.join(' / ')}`);
  } finally {
    await app.close();
  }
  fs.writeFileSync(out, JSON.stringify(scenes));
  console.log(`electron: ${Object.entries(scenes).map(([k, v]) => `${k}=${v.texts.length}`).join(' ')}`);
}

main().then(() => process.exit(0), (e) => {
  console.error(e.stack || String(e));
  process.exit(1);
});
