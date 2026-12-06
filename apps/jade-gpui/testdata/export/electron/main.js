// Electron 版の toHtml（renderer/exporthtml.js）を見本のメモで動かし、本文の HTML をファイルに書く。
//   jade-rs の export.rs のテスト「見本のメモの出力は Electron 版と同じ」の正解（../electron.html）を作り直すのに使う。
//   Electron 版（C:\projects\Jade）は読むだけで、何も書かない。ユーザーのデータは一時フォルダにする。
//   実行（C:\projects\Jade で）:
//     $env:KM_TEST_USER_DATA = "$env:TEMP\jade-export-ud"
//     .\node_modules\.bin\electron <このフォルダ>\main.js <見本の .md> <書き出す .html>
//   入力の頭が SAN: なら出力向けの無害化（sanitizeHtml）、SEC: なら伏せ字（secretRanges）の結果を書く（index.html）
const { app, BrowserWindow } = require('electron');
const path = require('path');
const fs = require('fs');
const [input, output] = process.argv.slice(-2);
app.disableHardwareAcceleration();
app.whenReady().then(async () => {
  let code = 1;
  try {
    const win = new BrowserWindow({ show: false, webPreferences: { contextIsolation: true } });
    win.webContents.on('console-message', (...a) => console.error('[renderer]', a[0]?.message ?? a[2]));
    await win.loadFile(path.join(__dirname, 'index.html'));
    const text = fs.readFileSync(input, 'utf8');
    const html = await win.webContents.executeJavaScript(`window.__run(${JSON.stringify(text)})`, true);
    fs.writeFileSync(output, html);
    code = 0;
  } catch (e) { console.error(e); }
  app.exit(code);
});
