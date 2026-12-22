// 字の突き合わせ（tools/parity-text）で、両方の版の書き出しが同じにする所
const fs = require('fs');
const path = require('path');

// 窓の中の大きさ（論理ピクセル。両方の版で同じにする）。縦に長いのは、下に隠れて見えないだけの文字を「出ていない」と数えないため
//   （行の高さは両方の版で違うので、同じ窓でも見える所の終わりがずれる）
const W = 1280;
const H = 2400;

// 撮る拡大率（画面の拡大率によらず、両方の版で同じにする。折り返しと「…」の場所が PC で変わらないように）
const SCALE = 1;

// 設定のページの並び（Electron 版の #settings-nav の data-pane の順。jade-gpui の #set-page-番号 の番号）
const PAGES = ['look', 'editor', 'memo', 'list', 'window', 'info'];

// フォルダの中のファイルを { 相対パス: 中身 } にする
function readTree(root, rel = '', o = {}) {
  for (const e of fs.readdirSync(path.join(root, rel), { withFileTypes: true })) {
    const r = rel ? `${rel}/${e.name}` : e.name;
    if (e.isDirectory()) readTree(root, r, o);
    else o[r] = fs.readFileSync(path.join(root, r), 'utf8');
  }
  return o;
}

// 見本の Vault の更新日時を、決まった日時にする（両方の版で、一覧とホームの並び・時刻の字を同じにする）
function stampTimes(root) {
  const all = [];
  const walk = (rel) => {
    for (const e of fs.readdirSync(path.join(root, rel), { withFileTypes: true })) {
      const r = rel ? `${rel}/${e.name}` : e.name;
      if (e.isDirectory()) walk(r);
      else all.push(r);
    }
  };
  walk('');
  all.sort();
  all.forEach((r, i) => {
    const t = new Date(Date.UTC(2025, 0, 15, 3, i, 0));
    fs.utimesSync(path.join(root, r), t, t);
  });
}

module.exports = { W, H, SCALE, PAGES, readTree, stampTimes };
