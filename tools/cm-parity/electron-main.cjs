// Electron 版の編集欄を、窓を出さずに動かす係（Electron の main）。tools/cm-parity/cm.mjs が起こす。
//   命令は cm.mjs が開いた 127.0.0.1 のソケット（CM_PARITY_PORT）に 1 行 1 つの JSON（{ id, cmd, ... }）、返事も 1 行 1 つの JSON。
//   （Windows では、node から起こした Electron の標準入力がすぐ閉じてしまうため、標準入出力は使わない）
//   キーとマウスは、DevTools のプロトコル（Input.dispatchKeyEvent など）で送る。合成の KeyboardEvent と違い、
//   ブラウザの既定の動き（割り当ての無いキーでのカーソルの移動・文字の入力）まで本物と同じになる。
//   ユーザーの画面・キーボード・マウス・クリップボードは使わない。設定の置き場所は一時フォルダ（%APPDATA%\Jade には触らない）。
const { app, BrowserWindow } = require('electron');
const path = require('path');
const os = require('os');
const fs = require('fs');
const { pathToFileURL } = require('url');
const readline = require('readline');
const net = require('net');

const JADE = process.env.JADE_ELECTRON_REPO || 'C:\\projects\\Jade';
const W = Number(process.env.CM_PARITY_W || 1000);
const H = Number(process.env.CM_PARITY_H || 800);

// Electron 版の設定や Jade の userData に触らないよう、置き場所を一時フォルダに替える（ready の前に）
const userData = fs.mkdtempSync(path.join(os.tmpdir(), 'cm-parity-'));
app.setPath('userData', userData);
app.disableHardwareAcceleration();

// CM_PARITY_LOG を渡すと、返事と立ち上げの経過をそのファイルにも書く（標準出力が読めないときの切り分け）
const trace = (s) => process.env.CM_PARITY_LOG && fs.appendFileSync(process.env.CM_PARITY_LOG, `${s}\n`);
let sock = null;
const reply = (o) => {
  trace(JSON.stringify(o).slice(0, 500));
  sock?.write(`${JSON.stringify(o)}\n`);
};

app.whenReady().then(async () => {
  const win = new BrowserWindow({ show: false, width: W, height: H, useContentSize: true, webPreferences: { contextIsolation: true, nodeIntegration: false, backgroundThrottling: false, offscreen: true } });
  // 隠した窓では requestAnimationFrame が 1 秒に 1 回に絞られ、CodeMirror の測り直し（スクロールも）が遅れる。
  // offscreen の描画にすると、窓を出さずに決まった速さで描く（描いた画は使わない）
  win.webContents.setFrameRate(120);
  win.webContents.on('console-message', (...args) => {
    const d = args[0]?.message !== undefined ? args[0] : { level: args[1], message: args[2] };
    if (d.level === 'error' || d.level === 3) process.stderr.write(`[renderer] ${d.message}\n`);
  });
  const dbg = win.webContents.debugger;
  trace('ready');
  // 読み込みの終わりは待たない（編集欄の立ち上がりは waitReady が window.cmReady で見る）
  win.loadFile(path.join(__dirname, 'host.html'), { query: { jade: pathToFileURL(JADE).href.replace(/\/$/, ''), nowrap: process.env.CM_PARITY_NOWRAP === '1' ? '1' : '' } }).catch((e) => trace(`load: ${e.message}`));
  await waitReady(win);
  trace('loaded');
  dbg.attach('1.3');
  // 窓が前に無くても、フォーカスがあるものとして動かす（CodeMirror は、フォーカスの無い編集欄でカーソルを描かない・選択を読まない）
  await dbg.sendCommand('Emulation.setFocusEmulationEnabled', { enabled: true });
  trace('cm ready');
  const send = (method, params) => dbg.sendCommand(method, params);
  const js = (code) => win.webContents.executeJavaScript(code, true);

  const handlers = {
    // 渡した式を画面側で評価する（window.cm の関数を呼ぶ）
    eval: ({ code }) => js(code),
    // キーを 1 つ（keyDown と keyUp）。ev は { key, code, keyCode, text, modifiers }
    key: async ({ ev }) => {
      const base = { key: ev.key, code: ev.code, windowsVirtualKeyCode: ev.keyCode, nativeVirtualKeyCode: ev.keyCode, modifiers: ev.modifiers };
      await send('Input.dispatchKeyEvent', { ...base, type: ev.text ? 'keyDown' : 'rawKeyDown', ...(ev.text ? { text: ev.text, unmodifiedText: ev.text } : {}) });
      await send('Input.dispatchKeyEvent', { ...base, type: 'keyUp' });
    },
    // 文字を入れる（IME で確定したのと同じ。jade-rs の text と同じ道）
    text: ({ text }) => send('Input.insertText', { text }),
    // マウスの出来事を 1 つ（type: mousePressed・mouseReleased・mouseMoved）
    mouse: ({ type, x, y, clickCount = 1, modifiers = 0, buttons }) =>
      send('Input.dispatchMouseEvent', { type, x, y, button: type === 'mouseMoved' && !buttons ? 'none' : 'left', buttons: buttons ?? (type === 'mousePressed' ? 1 : 0), clickCount, modifiers }),
    wheel: ({ x, y, dy }) => send('Input.dispatchMouseEvent', { type: 'mouseWheel', x, y, deltaX: 0, deltaY: dy }),
  };

  sock = net.connect(Number(process.env.CM_PARITY_PORT), '127.0.0.1');
  await new Promise((r, j) => (sock.once('connect', r), sock.once('error', j)));
  const rl = readline.createInterface({ input: sock });
  rl.on('line', async (line) => {
    trace(`line: ${line.slice(0, 80)}`);
    let req;
    try {
      req = JSON.parse(line);
    } catch (e) {
      return reply({ id: null, error: `読めない命令: ${e.message}` });
    }
    if (req.cmd === 'quit') return app.exit(0);
    try {
      const h = handlers[req.cmd];
      if (!h) throw new Error(`知らない命令: ${req.cmd}`);
      reply({ id: req.id, ok: (await h(req)) ?? null });
    } catch (e) {
      reply({ id: req.id, error: String(e?.message ?? e) });
    }
  });
  rl.on('close', () => (trace('socket closed'), app.exit(0)));
  reply({ id: 0, ok: 'ready' });
}).catch((e) => {
  process.stderr.write(`起動できませんでした: ${e?.stack ?? e}\n`);
  app.exit(1);
});

app.on('will-quit', () => fs.rmSync(userData, { recursive: true, force: true }));

async function waitReady(win) {
  for (let i = 0; i < 200; i++) {
    if (await win.webContents.executeJavaScript('window.cmReady === true', true)) return;
    await new Promise((r) => setTimeout(r, 50));
  }
  const err = await win.webContents.executeJavaScript('String(window.cmError ?? "")', true);
  throw new Error(`編集欄が立ちませんでした（10 秒）${err}`);
}
