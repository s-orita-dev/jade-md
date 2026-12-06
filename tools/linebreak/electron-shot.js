// Electron 版で 1 つのメモを開き、窓の大きさを変えて撮る（jade-gpui の折り返しと並べて見るため）。
//   設定・キャッシュは一時フォルダに置き、%APPDATA%\Jade には触れない。窓は表示せず、capturePage で撮る（tools/visual/electron-shoot.js と同じ）。
// 使い方: node tools/linebreak/electron-shot.js --jade C:\projects\Jade --note <メモの .md> --widths 1280,1000 --out <画像の置き場>
const fs = require('fs');
const path = require('path');

const args = Object.fromEntries(process.argv.slice(2).reduce((a, v, i, all) => (i % 2 ? a : [...a, [v.replace(/^--/, ''), all[i + 1]]]), []));
for (const k of ['jade', 'note', 'out']) if (!args[k]) throw new Error(`--${k} がありません`);
const widths = (args.widths || '1280').split(',').map(Number);

async function main() {
  const { App, sleep } = require(path.join(args.jade, 'test', 'e2e', 'lib.js'));
  const name = path.basename(args.note);
  const app = await App.launch({ files: { [name]: fs.readFileSync(args.note, 'utf8') }, inspectMain: true });
  try {
    await app.key('Ctrl+P');
    await app.type(path.basename(name, '.md'));
    await sleep(600);
    await app.key('Enter');
    await sleep(1500);
    fs.mkdirSync(args.out, { recursive: true });
    for (const w of widths) {
      await app.mainRun(`process.mainModule.require('electron').BrowserWindow.getAllWindows()[0].setSize(${w}, 800)`);
      await sleep(800);
      const data = await app.mainRun(`process.mainModule.require('electron').BrowserWindow.getAllWindows()[0].webContents.capturePage(undefined, { stayHidden: true }).then((img) => img.toPNG().toString('base64'))`);
      const file = path.join(args.out, `electron-${w}.png`);
      fs.writeFileSync(file, Buffer.from(data, 'base64'));
      console.log(`撮影: ${file}`);
    }
  } finally {
    await app.close();
  }
}

main().then(() => process.exit(0), (e) => { console.error(e.stack || String(e)); process.exit(1); });
