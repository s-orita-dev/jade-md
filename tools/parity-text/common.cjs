// 字の突き合わせ（tools/parity-text）で、両方の版の書き出しが同じにする所
const fs = require('fs');
const path = require('path');

// 窓の中の大きさ（論理ピクセル。両方の版で同じにする）
const W = 1280;
const H = 800;

// 撮る拡大率（両方の版で同じにする）。画面の拡大率のまま撮ると、125% と 100% で字の位置の刻みが変わり、字が見つかる・
//   見つからないが入れ替わって、同じコミットで結果が変わった（2026-12-02）。Electron 版は --force-device-scale-factor、
//   jade-gpui は JADE_E2E_SCALE で決め打ちにし、書き出しの場面ごとに撮った拡大率を残す（compare.mjs の scaleProblems）。
//   関門は 1 で回す。run.mjs の --scale 1.25 は、環境変数 JADE_PARITY_SCALE で子のプロセスに渡す（125% の画面で隠れる差を洗うとき）
const SCALE = Number(process.env.JADE_PARITY_SCALE || 1);
if (!(SCALE >= 0.5 && SCALE <= 4)) throw new Error(`JADE_PARITY_SCALE は 0.5〜4 の数にします（${process.env.JADE_PARITY_SCALE}）`);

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
