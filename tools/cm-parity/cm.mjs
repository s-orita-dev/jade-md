// Electron 版の編集欄（CodeMirror 6）の側の操作の口。electron-main.cjs を子のプロセスで起こし、命令を 1 行ずつ送る。
//   キーの書き方は jade-rs の E2E と同じ（'Ctrl+Shift+ArrowLeft'）。キーボードの配列は US として送る
//   （CodeMirror は、Shift 付きの記号のキーも keyCode から元のキーの名前を引く。Ctrl+Shift+8 が '*' でも 'Mod-Shift-8' に当たる）。
import { spawn } from 'node:child_process';
import { createServer } from 'node:net';
import { existsSync } from 'node:fs';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';

const HERE = dirname(fileURLToPath(import.meta.url));
export const JADE_ELECTRON = process.env.JADE_ELECTRON_REPO ?? 'C:\\projects\\Jade';
const ELECTRON = join(JADE_ELECTRON, 'node_modules', 'electron', 'dist', 'electron.exe');

// ---------- キーの書き方 → DevTools のキーの出来事 ----------
// 名前のあるキー: [key, code, keyCode, text]
const NAMED = {
  enter: ['Enter', 'Enter', 13, '\r'], backspace: ['Backspace', 'Backspace', 8], delete: ['Delete', 'Delete', 46],
  tab: ['Tab', 'Tab', 9], escape: ['Escape', 'Escape', 27], space: [' ', 'Space', 32, ' '],
  arrowleft: ['ArrowLeft', 'ArrowLeft', 37], arrowup: ['ArrowUp', 'ArrowUp', 38], arrowright: ['ArrowRight', 'ArrowRight', 39], arrowdown: ['ArrowDown', 'ArrowDown', 40],
  home: ['Home', 'Home', 36], end: ['End', 'End', 35], pageup: ['PageUp', 'PageUp', 33], pagedown: ['PageDown', 'PageDown', 34],
};
// US 配列で Shift を押したときの字
const SHIFTED = { 1: '!', 2: '@', 3: '#', 4: '$', 5: '%', 6: '^', 7: '&', 8: '*', 9: '(', 0: ')', '[': '{', ']': '}', '/': '?', '.': '>', ',': '<', ';': ':', "'": '"', '-': '_', '=': '+', '`': '~', '\\': '|' };
const PUNCT = { '[': ['BracketLeft', 219], ']': ['BracketRight', 221], '/': ['Slash', 191], '.': ['Period', 190], ',': ['Comma', 188], ';': ['Semicolon', 186], "'": ['Quote', 222], '-': ['Minus', 189], '=': ['Equal', 187], '`': ['Backquote', 192], '\\': ['Backslash', 220] };
const MOD_BITS = { alt: 1, ctrl: 2, control: 2, meta: 4, shift: 8 };

export function cdpKey(combo) {
  const parts = combo.split('+');
  let name = parts.pop();
  if (name === '') name = '+';
  let modifiers = 0;
  for (const m of parts) {
    const bit = MOD_BITS[m.toLowerCase()];
    if (!bit) throw new Error(`知らない修飾キー: ${m}（${combo}）`);
    modifiers |= bit;
  }
  const shift = !!(modifiers & 8);
  const ctrlOrAlt = !!(modifiers & 3);
  const named = NAMED[name.toLowerCase()];
  if (named) {
    const [key, code, keyCode, text] = named;
    return { key, code, keyCode, text: ctrlOrAlt ? undefined : text, modifiers };
  }
  if (name.length !== 1) throw new Error(`知らないキー: ${combo}`);
  let code, keyCode, key;
  if (/[a-z]/i.test(name)) {
    code = `Key${name.toUpperCase()}`;
    keyCode = name.toUpperCase().charCodeAt(0);
    key = shift ? name.toUpperCase() : name.toLowerCase();
  } else if (/\d/.test(name)) {
    code = `Digit${name}`;
    keyCode = name.charCodeAt(0);
    key = shift ? SHIFTED[name] : name;
  } else if (PUNCT[name]) {
    [code, keyCode] = PUNCT[name];
    key = shift ? SHIFTED[name] : name;
  } else throw new Error(`知らないキー: ${combo}`);
  return { key, code, keyCode, text: ctrlOrAlt ? undefined : key, modifiers };
}

const MOUSE_MODS = (mods = '') => mods.split('+').filter(Boolean).reduce((b, m) => b | (MOD_BITS[m.toLowerCase()] ?? 0), 0);

export class Cm {
  // nowrap: 長い行を折り返さない CodeMirror 6（jade-rs の設定「長い行を枠の中で折り返す」をオフにしたときの手本。host.mjs）
  static async launch({ width = 1000, height = 800, nowrap = false } = {}) {
    if (!existsSync(ELECTRON)) throw new Error(`Electron 版の electron.exe がありません: ${ELECTRON}（Electron 版で npm install が要ります）`);
    const cm = new Cm();
    cm.seq = 0;
    cm.pending = new Map();
    cm.stderr = '';
    // 命令の道: 127.0.0.1 の空いているポートで待ち、Electron の側からつないでもらう（electron-main.cjs の頭の説明）
    const server = createServer();
    await new Promise((r) => server.listen(0, '127.0.0.1', r));
    const connected = new Promise((r) => server.once('connection', r));
    cm.proc = spawn(ELECTRON, [join(HERE, 'electron-main.cjs')], {
      env: childEnv({ JADE_ELECTRON_REPO: JADE_ELECTRON, CM_PARITY_W: String(width), CM_PARITY_H: String(height), CM_PARITY_PORT: String(server.address().port), CM_PARITY_NOWRAP: nowrap ? '1' : '' }),
      stdio: ['ignore', 'ignore', 'pipe'],
      windowsHide: true,
    });
    cm.proc.stderr.on('data', (d) => (cm.stderr = (cm.stderr + d).slice(-20000)));
    const exited = new Promise((_, reject) => cm.proc.on('exit', (code) => {
      const e = new Error(`Electron 版が終了しました（${code}）\n${cm.stderr.slice(-2000)}`);
      for (const p of cm.pending.values()) p.reject(e);
      cm.pending.clear();
      reject(e);
    }));
    exited.catch(() => {});
    const timeout = new Promise((_, reject) => setTimeout(() => reject(new Error(`Electron 版が 30 秒で立ちませんでした\n${cm.stderr}`)), 30_000).unref());
    const ready = new Promise((resolve, reject) => cm.pending.set(0, { resolve, reject }));
    cm.sock = await Promise.race([connected, exited, timeout]);
    server.close();
    let buf = '';
    cm.sock.setEncoding('utf8');
    cm.sock.on('data', (d) => {
      buf += d;
      let i;
      while ((i = buf.indexOf('\n')) >= 0) {
        const line = buf.slice(0, i).trim();
        buf = buf.slice(i + 1);
        if (!line) continue;
        const msg = JSON.parse(line);
        const p = cm.pending.get(msg.id);
        if (!p) continue;
        cm.pending.delete(msg.id);
        if (msg.error) p.reject(new Error(msg.error));
        else p.resolve(msg.ok);
      }
    });
    cm.sock.on('error', () => {});
    await Promise.race([ready, exited, timeout]);
    return cm;
  }

  send(cmd, args = {}) {
    const id = ++this.seq;
    return new Promise((resolve, reject) => {
      // 返事が来ない（画面側が止まった）ときに、並びごと「落ちた・返事なし」にできるよう、時間を切る
      const timer = setTimeout(() => {
        this.pending.delete(id);
        reject(new Error(`Electron 版の命令 ${cmd} の返事がありません（10 秒）`));
      }, 10_000);
      timer.unref();
      const done = (f) => (v) => (clearTimeout(timer), f(v));
      this.pending.set(id, { resolve: done(resolve), reject: done(reject) });
      this.sock.write(JSON.stringify({ id, cmd, ...args }) + '\n');
    });
  }

  eval(code) {
    return this.send('eval', { code });
  }
  frame() {
    return this.eval('cm.frame()');
  }
  load(doc, w, h) {
    return this.eval(`cm.load(${JSON.stringify(doc)}, ${w}, ${h})`);
  }
  select(anchor, head = anchor) {
    return this.eval(`cm.select(${anchor}, ${head})`);
  }
  state() {
    return this.eval('cm.state()');
  }
  async key(combo) {
    for (const k of combo.split(' ').filter(Boolean)) await this.send('key', { ev: cdpKey(k) });
    await this.frame();
  }
  async type(text) {
    await this.send('text', { text });
    await this.frame();
  }
  async paste(text, html = null) {
    await this.eval(`cm.paste(${JSON.stringify(text)}, ${JSON.stringify(html)})`);
  }
  coords(pos, side = 1) {
    return this.eval(`cm.coords(${pos}, ${side})`);
  }
  async mouse(type, x, y, { clicks = 1, mods = '', buttons } = {}) {
    await this.send('mouse', { type, x, y, clickCount: clicks, modifiers: MOUSE_MODS(mods), buttons });
  }
  async click(x, y, { clicks = 1, mods = '' } = {}) {
    // ダブル・トリプルは、1 回目から順に clickCount を上げて押す（本物の OS と同じ並び）
    for (let c = 1; c <= clicks; c++) {
      await this.mouse('mousePressed', x, y, { clicks: c, mods });
      await this.mouse('mouseReleased', x, y, { clicks: c, mods });
    }
    await this.frame();
  }
  async wheel(x, y, dy) {
    await this.send('wheel', { x, y, dy });
    await this.frame();
  }
  async close() {
    try {
      this.proc.stdin.write(JSON.stringify({ cmd: 'quit' }) + '\n');
    } catch {}
    await new Promise((r) => {
      if (this.proc.exitCode !== null) return r();
      const t = setTimeout(() => (this.proc.kill(), r()), 3000);
      this.proc.on('exit', () => (clearTimeout(t), r()));
    });
  }
}

// 子のプロセスの環境（ELECTRON_RUN_AS_NODE が残っていると、Electron が node として動いて窓を作れないので外す）
function childEnv(extra) {
  const env = { ...process.env, ...extra };
  delete env.ELECTRON_RUN_AS_NODE;
  return env;
}
