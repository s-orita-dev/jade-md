// 描いた形の表の上の点（画面の座標）で押す・離すドラッグを、両側に流して、選択とコピーの中身を比べる（R167 のレビュー）。
//   node tools/cm-parity/table-points.mjs [--locked] [--dbl]
//     --locked: 閲覧専用（Electron 版は鍵ボタンと同じ setViewLocked、jade-rs は Ctrl+Shift+E）で流す
//     --dbl: ドラッグでなく、各点のダブルクリックで選ぶ範囲を比べる
//   点は役割で決める: 上の行・下の行（字の上）と、表の上半分（1 行目）・下半分（最後の行）× 左の余白・右の空き・セルの上・
//   行の境の線、と見出しの列の境目（top:col）。両側で、同じ役割の点の座標をそれぞれの画面から取る（字の位置ではなく、画面の座標で押す）
import { launchBoth } from './sides.mjs';

export const TABLE_DOC = '上の行です\n\n| 列A | 列B |\n|---|---|\n| 1 | 2 |\n| 3 | 4 |\n| 5 | 6 |\n\n下の行です\n';

// 役割 → 座標。table: { left, right, rows: [{ top, bottom, cells: [{x,y,l,r}] }] }・above・below: {x,y}・contentRight
export function pointOf(role, g) {
  if (role === 'above') return g.above;
  if (role === 'below') return g.below;
  const [half, kind] = role.split(':');
  const row = half === 'top' ? g.rows[0] : g.rows[g.rows.length - 1];
  const y = (row.top + row.bottom) / 2;
  if (kind === 'left') return { x: g.left - 3, y };
  if (kind === 'right') return { x: g.contentRight - 20, y };
  if (kind === 'cell') return row.cells[0];
  // 列の境目（1 列目と 2 列目のセルの間）
  if (kind === 'col') return { x: (row.cells[0].r + row.cells[1].l) / 2, y };
  // 行の境の線（この行の上の端。1 行目なら見出しの下の線、最後の行なら最後の行の上の線）
  return { x: row.cells[0].x, y: half === 'top' ? row.bottom : row.top };
}

export const ROLES = ['top:left', 'top:right', 'top:cell', 'top:line', 'top:col', 'bottom:left', 'bottom:right', 'bottom:cell', 'bottom:line'];

// CodeMirror の側の座標（表は .cm-table-view の中の <table>）
export async function cmGeometry(cm) {
  return cm.cm.eval(`(() => {
    const t = document.querySelector('.cm-table-view table');
    const r = t.getBoundingClientRect();
    const rows = [...t.querySelectorAll('tr')].map((tr) => {
      const b = tr.getBoundingClientRect();
      return { top: b.top, bottom: b.bottom, cells: [...tr.children].map((td) => { const c = td.getBoundingClientRect(); return { x: c.left + c.width / 2, y: c.top + c.height / 2, l: c.left, r: c.right }; }) };
    });
    const content = document.querySelector('.cm-content').getBoundingClientRect();
    const at = (pos) => { const c = window.cm.coords(pos); return { x: c.x + 1, y: c.y }; };
    const text = window.cm.state().text;
    return { left: r.left, right: r.right, rows, contentRight: content.right, above: at(2), below: at(text.indexOf('下の行') + 3) };
  })()`);
}

// jade-rs の側の座標（表の行は #ln-番号、セルは editing.cells の "行:列"）
export async function rsGeometry(rs, text) {
  const s = await rs.app.state();
  const byLine = new Map();
  for (const [k, c] of Object.entries(s.editing.cells ?? {})) {
    const [line] = k.split(':').map(Number);
    if (!byLine.has(line)) byLine.set(line, []);
    byLine.get(line).push({ x: c[0] + c[2] / 2, y: c[1] + c[3] / 2, l: c[0], r: c[0] + c[2], t: c[1], b: c[1] + c[3] });
  }
  const lines = [...byLine.keys()].sort((a, b) => a - b);
  const rows = lines.map((n) => {
    const cs = byLine.get(n).sort((a, b) => a.x - b.x);
    return { top: Math.min(...cs.map((c) => c.t)), bottom: Math.max(...cs.map((c) => c.b)), cells: cs };
  });
  const all = rows.flatMap((r) => r.cells);
  const row0 = (await rs.app.bounds(`#ln-${lines[0]}`)).visible;
  const p = async (pos) => {
    const q = await rs.app.point(pos);
    return { x: q.x + 1, y: q.y + q.h / 2 };
  };
  return {
    left: Math.min(...all.map((c) => c.l)),
    right: Math.max(...all.map((c) => c.r)),
    rows,
    contentRight: row0[0] + row0[2],
    above: await p(2),
    below: await p(text.indexOf('下の行') + 3),
    rowLeft: row0[0],
  };
}

const cmCopy = (cm) => cm.cm.eval(`(() => { const dt = new DataTransfer(); document.querySelector('.cm-content').dispatchEvent(new ClipboardEvent('copy', { clipboardData: dt, bubbles: true, cancelable: true })); return dt.getData('text/plain'); })()`);
// ブラウザの選択（閲覧専用の表のセルの文字は、CodeMirror でなくブラウザが選ぶ。table.js の onMouseDown）
const cmDomSel = (cm) => cm.cm.eval('String(window.getSelection())');

async function dragCm(cm, a, b) {
  await cm.cm.mouse('mousePressed', a.x, a.y);
  await cm.cm.mouse('mouseMoved', (a.x + b.x) / 2, (a.y + b.y) / 2, { buttons: 1 });
  await cm.cm.mouse('mouseMoved', b.x, b.y, { buttons: 1 });
  await cm.cm.mouse('mouseReleased', b.x, b.y);
  await cm.cm.frame();
}

async function dragRs(rs, a, b) {
  await rs.app.mouse('down', a.x, a.y);
  await rs.app.mouse('move', (a.x + b.x) / 2, (a.y + b.y) / 2);
  await rs.app.mouse('move', b.x, b.y);
  await rs.app.mouse('up', b.x, b.y);
  await rs.app.send('frame');
}

// jade-rs の閲覧専用を、望む側にそろえる（Ctrl+Shift+E で切り替える）
async function rsLock(rs, on) {
  if ((await rs.app.state()).doc.locked !== on) {
    await rs.app.key('Ctrl+Shift+E');
    await rs.app.waitFor((s) => s.doc.locked === on, { message: `閲覧専用が ${on} にならない` });
  }
}

// 両側で本文を入れ、カーソルを尻に置き、点の座標を測る
async function prepare(both, text, locked) {
  const { cm, rs } = both;
  await cm.load(text);
  if (locked) await cm.cm.eval('cm.lock(true)');
  await cm.select(text.length, text.length);
  const gc = await cmGeometry(cm);
  await rs.load(text);
  await rsLock(rs, locked);
  await rs.select(text.length, text.length);
  await rs.app.send('frame');
  const gr = await rsGeometry(rs, text);
  // jade-rs の左の余白は、行の枠の中（行の左の端から 2px）。Electron 版の表の左の 3px 外と同じ役割
  const pr = (role) => (role.endsWith(':left') ? { ...pointOf(role, gr), x: gr.rowLeft + 2 } : pointOf(role, gr));
  return { pc: (role) => pointOf(role, gc), pr };
}

async function results(both) {
  const { cm, rs } = both;
  const cs = await cm.snap();
  const cmRes = { sels: cs.sels, copy: await cmCopy(cm), dom: await cmDomSel(cm) };
  const rsState = await rs.app.state();
  await rs.app.setClipboard('');
  await rs.app.key('Ctrl+C');
  await rs.app.send('frame');
  return { cm: cmRes, rs: { sels: rsState.editing.selections, copy: await rs.app.clipboard(), cellEdit: !!rsState.editing.cell } };
}

// 両側で 1 つの組を流す。{ cm: { sels, copy, dom }, rs: { sels, copy, cellEdit } }
export async function playPair(both, from, to, { text = TABLE_DOC, locked = false } = {}) {
  const { pc, pr } = await prepare(both, text, locked);
  await dragCm(both.cm, pc(from), pc(to));
  await dragRs(both.rs, pr(from), pr(to));
  return results(both);
}

// 両側で 1 つの点をダブルクリックする
export async function playDbl(both, role, { text = TABLE_DOC, locked = false } = {}) {
  const { pc, pr } = await prepare(both, text, locked);
  const a = pc(role);
  // 1 回目と 2 回目の間を、人の手のダブルクリックほどあける。Electron 版は、離した後の setTimeout で記号の表示を
  //   戻す（dragselect.js の release）ので、間をあけずに送ると、表を描いたまま 2 回目を押すことになり、人の手と違う
  for (let c = 1; c <= 2; c++) {
    if (c === 2) await new Promise((r) => setTimeout(r, 150));
    await both.cm.cm.mouse('mousePressed', a.x, a.y, { clicks: c });
    await both.cm.cm.mouse('mouseReleased', a.x, a.y, { clicks: c });
  }
  await both.cm.cm.frame();
  await new Promise((r) => setTimeout(r, 100));
  const b = pr(role);
  for (let n = 1; n <= 2; n++) await both.rs.app.clickAt(b.x, b.y, { clicks: n });
  await both.rs.app.send('frame');
  return results(both);
}

if (import.meta.url === `file:///${process.argv[1].replace(/\\/g, '/')}`) {
  const locked = process.argv.includes('--locked');
  const dbl = process.argv.includes('--dbl');
  const both = await launchBoth();
  const runs = [];
  if (dbl) for (const t of ROLES) runs.push([t]);
  else {
    for (const t of ROLES) runs.push(['above', t], [t, 'above'], [t, 'below'], ['below', t]);
    for (const a of ['top:left', 'top:right', 'top:cell']) for (const b of ['bottom:left', 'bottom:right', 'bottom:cell']) runs.push([a, b]);
  }
  let diff = 0;
  try {
    for (const run of runs) {
      const r = dbl ? await playDbl(both, run[0], { locked }) : await playPair(both, run[0], run[1], { locked });
      const same = JSON.stringify(r.cm.sels) === JSON.stringify(r.rs.sels) && r.cm.copy === r.rs.copy;
      if (!same) diff++;
      const dom = r.cm.dom ? `（ブラウザの選択 ${JSON.stringify(r.cm.dom.slice(0, 20))}）` : '';
      console.log(`${run.join(' → ')}: ${same ? `同じ${dom}` : `CM ${JSON.stringify(r.cm.sels)} ${JSON.stringify(r.cm.copy.slice(0, 30))}${dom} ／ RS ${JSON.stringify(r.rs.sels)} ${JSON.stringify(r.rs.copy.slice(0, 30))}${r.rs.cellEdit ? '（セルの編集）' : ''}`}`);
    }
    console.log(`${runs.length} 組のうち食い違い ${diff}${locked ? '（閲覧専用）' : ''}`);
  } finally {
    await both.cm.close();
    await both.rs.close();
  }
}
