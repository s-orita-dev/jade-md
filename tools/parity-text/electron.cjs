// Electron 版 Jade を隠したウィンドウで起動し、場面ごとに、画面に出ている字・アイコン・地と枠の線を JSON に書く
//   （字の突き合わせの道具。README.md）。起動と操作は Electron 版の E2E の道具（<Jade>/test/e2e/lib.js）。
//   設定は一時フォルダで、%APPDATA%\Jade には触れない。Electron 版のリポジトリは読むだけ。
// 使い方: node electron.cjs <Jade> <jade-rs> <theme> <shape> <out.json>
const fs = require('fs');
const path = require('path');
const { stampTimes, readTree, W, H, SCALE } = require('./common.cjs');
// jade-rs で出さないテーマ（2026-12-01 のユーザーの決め。R170）。Electron 版の設定のテーマの表から、撮る前に外す
const { DROPPED_THEMES } = require('../theme-css.mjs');

const [jade, repo, theme, shape, out] = process.argv.slice(2);

// ---- 画面の中で動かす: 見えている物を集める ----
function collect() {
  const vw = innerWidth;
  const vh = innerHeight;
  const rgba = (s) => {
    const m = s && s.match(/rgba?\(([^)]+)\)/);
    if (!m) return null;
    const p = m[1].split(/[,\s/]+/).filter(Boolean).map(Number);
    return [p[0], p[1], p[2], p.length > 3 ? p[3] : 1];
  };
  const opacityOf = (el) => {
    let op = 1;
    for (let e = el; e; e = e.parentElement) op *= parseFloat(getComputedStyle(e).opacity);
    return op;
  };
  const withOpacity = (c, el) => (c ? [c[0], c[1], c[2], +(c[3] * opacityOf(el)).toFixed(3)] : null);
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
  const box = (r) => ({ x: r.left, y: r.top, w: r.width, h: r.height });
  const texts = [];
  const pushText = (el, rect, text, cs, kind) => {
    if (!rect.width || !rect.height || !onTop(el, rect)) return;
    const c = rgba(cs.color);
    if (!c) return;
    texts.push({
      ...box(rect),
      text: text.trim().slice(0, 40),
      kind,
      color: withOpacity(c, el),
      weight: Number(cs.fontWeight),
      size: parseFloat(cs.fontSize),
      italic: cs.fontStyle === 'italic',
      family: cs.fontFamily.split(',')[0].replace(/["']/g, '').trim(),
      // 字体の並びの全部（並びの中の字体で描いた日本語を、字体の違いにしないため。compare.mjs の textDiffs）
      families: cs.fontFamily.split(',').map((f) => f.replace(/["']/g, '').trim()),
      where: where(el),
    });
  };
  const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
  let n;
  while ((n = walker.nextNode())) {
    if (!n.nodeValue.trim()) continue;
    const el = n.parentElement;
    if (!el) continue;
    const cs = getComputedStyle(el);
    if (cs.visibility === 'hidden' || cs.display === 'none') continue;
    // 折り返した text node は、行ごとの枠に、その行の文字だけを付ける（字ごとに枠を測り、上の端で行に分ける）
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
    for (const l of lines) {
      if (!l.text.trim()) continue;
      pushText(el, { left: l.left, top: l.top, width: l.right - l.left, height: l.bottom - l.top }, l.text, cs, 'text');
    }
  }
  // 入力欄（値か、空なら薄い案内の字）
  for (const el of document.querySelectorAll('input, textarea')) {
    if (['checkbox', 'range', 'color', 'radio'].includes(el.type)) continue;
    const rect = el.getBoundingClientRect();
    if (el.value) pushText(el, rect, el.value, getComputedStyle(el), 'input');
    else if (el.placeholder) pushText(el, rect, el.placeholder, getComputedStyle(el, '::placeholder'), 'placeholder');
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
      if (cs.display === 'none' || cs.visibility === 'hidden') continue;
      const elCs = getComputedStyle(el);
      if (elCs.display === 'none' || elCs.visibility === 'hidden') continue;
      pushText(el, rect, m[1], cs, 'pseudo');
    }
  }
  // アイコン（svg）: 線か塗りの色
  const icons = [];
  for (const el of document.querySelectorAll('svg')) {
    const rect = el.getBoundingClientRect();
    if (!rect.width || !rect.height || rect.width > 64 || rect.height > 64 || !onTop(el, rect)) continue;
    const cs = getComputedStyle(el);
    if (cs.visibility === 'hidden' || cs.display === 'none') continue;
    const c = rgba(cs.stroke && cs.stroke !== 'none' ? cs.stroke : cs.fill);
    if (!c || c[3] === 0) continue;
    // 透明度 0（乗せたときだけ出す表のコピーの印など）は、画面に見えていないので集めない。集めると、jade-rs の側で
    //   近くに描いた別の物の色と比べ、出る回と出ない回があった（2026-12-02。12-help の button.cm-cellcopy > svg）
    const color = withOpacity(c, el);
    if (color[3] < 0.01) continue;
    icons.push({ ...box(rect), color, where: where(el) });
  }
  // 地か枠の線のある箱
  const boxes = [];
  for (const el of all) {
    if (el instanceof SVGElement) continue;
    const rect = el.getBoundingClientRect();
    if (rect.width < 4 || rect.height < 4 || !onTop(el, rect)) continue;
    const cs = getComputedStyle(el);
    if (cs.visibility === 'hidden' || cs.display === 'none') continue;
    const bg = rgba(cs.backgroundColor);
    const bw = parseFloat(cs.borderTopWidth) || parseFloat(cs.borderBottomWidth) || parseFloat(cs.borderLeftWidth) || 0;
    const bc = bw > 0 && cs.borderStyle !== 'none' ? rgba(cs.borderTopWidth !== '0px' ? cs.borderTopColor : cs.borderBottomWidth !== '0px' ? cs.borderBottomColor : cs.borderLeftColor) : null;
    const hasBg = bg && bg[3] > 0;
    const hasBorder = bc && bc[3] > 0;
    if (!hasBg && !hasBorder) continue;
    boxes.push({ ...box(rect), bg: hasBg ? withOpacity(bg, el) : null, border: hasBorder ? withOpacity(bc, el) : null, where: where(el) });
  }
  return { texts, icons, boxes };
}

async function main() {
  const { App, sleep } = require(path.join(jade, 'test', 'e2e', 'lib.js'));
  const files = readTree(path.join(repo, 'tools', 'visual', 'vault'));
  const steps = JSON.parse(fs.readFileSync(path.join(__dirname, 'scenes.json'), 'utf8')).steps;
  // 拡大率は、画面の拡大率によらず決めた値で描かせる（common.cjs の SCALE。Emulation の deviceScaleFactor では字の位置の
  //   刻みが変わらなかったので、Chromium の起動の指定で決める）
  const app = await App.launch({
    files,
    prefs: { theme, shape, windowGlass: false },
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
      st.textContent = '*, *::before, *::after { animation: none !important; transition: none !important; }';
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
        // テーマの表から、jade-rs で出さないテーマの行を外し、番号（TH-01…）を振り直す（jade-rs の表と同じ並びにして比べる）
        await app.run((keys) => {
          const body = document.querySelector('#theme-table tbody');
          if (!body) return;
          for (const k of keys) body.querySelector(`[data-theme-key="${k}"]`)?.remove();
          body.querySelectorAll('.th-no').forEach((el, i) => (el.textContent = `TH-${String(i + 1).padStart(2, '0')}`));
        }, Object.keys(DROPPED_THEMES));
        // 撮った拡大率も残す（compare.mjs の scaleProblems）
        scenes[s.shot] = { ...(await app.run(collect)), scale: await app.run(() => devicePixelRatio) };
      }
    }
    if (app.errors.length) console.error(`画面側のエラー: ${app.errors.join(' / ')}`);
  } finally {
    await app.close();
  }
  fs.writeFileSync(out, JSON.stringify(scenes));
  console.log(`electron ${theme}/${shape}: ${Object.entries(scenes).map(([k, v]) => `${k}=${v.texts.length}`).join(' ')}`);
}

main().then(() => process.exit(0), (e) => {
  console.error(e.stack || String(e));
  process.exit(1);
});
