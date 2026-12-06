// Electron 版 Jade を、見本の Vault・決まったテーマと形・決まった窓の大きさで起動し、scenes.json の手順どおりに撮る。
//   起動と操作は Electron 版の E2E の道具（<Jade>/test/e2e/lib.js の App）を使う。
//   ・設定・キャッシュは一時フォルダ（KM_TEST_USER_DATA）に置き、%APPDATA%\Jade には触れない
//   ・ウィンドウは表示しない。キーは CDP で送り、画像はメインプロセスの capturePage（stayHidden）で撮る
//     （test/visual/run.js と同じ撮り方。表示しないウィンドウでは Page.captureScreenshot が返らないことがあるため）
//
// 使い方: node tools/visual/electron-shoot.js --jade C:\projects\Jade --vault <見本の Vault> --theme light --shape frame
//           --width 1280 --height 800 --out <画像の置き場>
const fs = require('fs');
const path = require('path');

function parseArgs(argv) {
  const o = {};
  for (let i = 0; i < argv.length; i += 2) {
    if (!argv[i].startsWith('--')) throw new Error(`知らない引数: ${argv[i]}`);
    o[argv[i].slice(2)] = argv[i + 1];
  }
  for (const k of ['jade', 'vault', 'theme', 'shape', 'out']) if (!o[k]) throw new Error(`--${k} がありません`);
  o.width = Number(o.width || 1280);
  o.height = Number(o.height || 800);
  return o;
}

// Vault のフォルダを { 相対パス: 中身 } にする（App.launch の files に渡す）
function readTree(root, rel = '', out = {}) {
  for (const e of fs.readdirSync(path.join(root, rel), { withFileTypes: true })) {
    const r = rel ? `${rel}/${e.name}` : e.name;
    if (e.isDirectory()) readTree(root, r, out);
    else out[r] = fs.readFileSync(path.join(root, r), 'utf8');
  }
  return out;
}

// 撮るたびに変わる物（カーソルの点滅・アニメーション）を止める
const STABILIZE_CSS = `
  *, *::before, *::after { animation: none !important; transition: none !important; caret-color: transparent !important; }
  .cm-cursorLayer { display: none !important; }
`;

async function capture(app, height, sleep) {
  // マウスを何も無い所に置く（前の操作の場所に残ると、その行がマウスを重ねた色になる）
  await app.cdp.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: 2, y: Math.floor(height / 2) });
  await app.run(async () => {
    await document.fonts.ready;
    await new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)));
  });
  const data = await Promise.race([
    app.mainRun(`process.mainModule.require('electron').BrowserWindow.getAllWindows()[0].webContents.capturePage(undefined, { stayHidden: true }).then((img) => img.toPNG().toString('base64'))`),
    sleep(20000).then(() => null),
  ]);
  if (!data) throw new Error('撮影が 20 秒で返ってきません');
  return Buffer.from(data, 'base64');
}

async function main() {
  const o = parseArgs(process.argv.slice(2));
  const lib = require(path.join(o.jade, 'test', 'e2e', 'lib.js'));
  const { App, sleep } = lib;
  const sceneDoc = JSON.parse(fs.readFileSync(path.join(__dirname, o.scenes || 'scenes.json'), 'utf8'));
  const scenes = sceneDoc.steps;
  // 場面のファイルの roots（見本の Vault の中のフォルダ名）を、それぞれ別のルートとして開く（run.ps1 と同じ）
  const roots = Array.isArray(sceneDoc.roots) ? sceneDoc.roots : [];
  const files = readTree(o.vault);
  fs.mkdirSync(o.out, { recursive: true });

  const app = await App.launch({
    files,
    prefs: { theme: o.theme, shape: o.shape, windowGlass: false },
    inspectMain: true,
    beforeStart: (a) => {
      // 見本の Vault の更新日時をそのまま写す（run.ps1 が決まった日時にしてある。jade-gpui と同じ並びにする）
      for (const rel of Object.keys(files)) {
        // 画像などの文字でないファイルは、文字として読むと壊れるので、元のバイトのまま写す
        fs.copyFileSync(path.join(o.vault, rel), path.join(a.vault, rel));
        const { mtime } = fs.statSync(path.join(o.vault, rel));
        fs.utimesSync(path.join(a.vault, rel), mtime, mtime);
      }
      // ルートを決めた場面: 一時の roots.json を、見本の Vault の中のフォルダごとのルートに書き換える
      if (roots.length) {
        const list = roots.map((name) => ({ name, dir: path.join(a.vault, name) }));
        fs.writeFileSync(path.join(a.userData, 'roots.json'), JSON.stringify(list));
      }
    },
  });
  try {
    await app.cdp.send('Emulation.setDeviceMetricsOverride', { width: o.width, height: o.height, deviceScaleFactor: 0, mobile: false });
    await app.run((css) => {
      const st = document.createElement('style');
      st.textContent = css;
      document.head.append(st);
    }, STABILIZE_CSS);
    for (const s of scenes) {
      if (s.app && s.app !== 'electron') continue;
      if (s.rclick) {
        // 右クリック（CSS ピクセル）。押して離すと contextmenu が出る
        const [x, y] = s.rclick;
        for (const type of ['mousePressed', 'mouseReleased']) await app.cdp.send('Input.dispatchMouseEvent', { type, x, y, button: 'right', clickCount: 1 });
      } else if (s.key) await app.key(s.key);
      else if (s.text) await app.type(s.text);
      else if (s.wait) await sleep(s.wait);
      else if (s.shot) {
        const file = path.join(o.out, `${s.shot}.png`);
        fs.writeFileSync(file, await capture(app, o.height, sleep));
        console.log(`撮影: ${file}`);
      }
    }
    if (app.errors.length) console.error(`画面側のエラー: ${app.errors.join(' / ')}`);
  } finally {
    await app.close();
  }
}

main().then(
  () => process.exit(0),
  (e) => {
    console.error(e.stack || String(e));
    process.exit(1);
  },
);
