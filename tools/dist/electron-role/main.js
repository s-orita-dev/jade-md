// 配り方の確かめ（tools/dist/check.ps1）で使う、Electron 版の役のアプリ。
// check.ps1 は Electron 版 Jade と同じ Electron（node_modules\electron\dist）にこれを入れて、試験用の別名（JadeTest）の
// インストーラーを作る。インストール先・登録・ショートカット・古い版の消し方は本物の Electron 版と同じで、中のアプリだけがこれになる。
// 窓を出さず、起動したこと（版・引数）を記録して終わる。データの場所は一時フォルダに向ける（本物の %APPDATA%\Jade に触れない）。
//   JADE_DIST_CHECK_LOG: 記録のファイル（無ければ %TEMP%\jade-dist-check-electron-role.jsonl）
//   JADE_DIST_CHECK_DATA: Electron のデータの場所（無ければ %TEMP%\jade-dist-check-electron-role-data）
//   JADE_DIST_CHECK_STAY: 記録した後、この秒数だけ動いたままでいる（動いている Electron 版をインストーラーが止めるかを見る）
const { app } = require('electron');
const fs = require('fs');
const os = require('os');
const path = require('path');

const log = process.env.JADE_DIST_CHECK_LOG || path.join(os.tmpdir(), 'jade-dist-check-electron-role.jsonl');
app.setPath('userData', process.env.JADE_DIST_CHECK_DATA || path.join(os.tmpdir(), 'jade-dist-check-electron-role-data'));

app.whenReady().then(() => {
  const rec = { version: app.getVersion(), exe: process.execPath, argv: process.argv.slice(1), at: new Date().toISOString() };
  fs.appendFileSync(log, JSON.stringify(rec) + '\n');
  setTimeout(() => app.quit(), Number(process.env.JADE_DIST_CHECK_STAY || 0) * 1000);
});
