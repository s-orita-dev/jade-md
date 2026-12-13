// tools/e2e/lib.mjs の、アプリを起動しない部分（キーの書き方の読み替え・落ちると分かっている印）を確かめる。
// 使い方: node --test tools/e2e-lib.test.mjs（関門の「道具のテスト」が回す）
import { test, after } from 'node:test';
import assert from 'node:assert/strict';
import { existsSync, readFileSync, mkdtempSync, mkdirSync, writeFileSync, rmSync, utimesSync } from 'node:fs';
import { join } from 'node:path';
import { tmpdir } from 'node:os';
import { execFileSync, spawnSync, spawn } from 'node:child_process';
import { gpuiKey, known, withApp, App, EXE, waitUntil, tryStartLock, startLimit, takeRunSlot, describeLocks, sweepTempDirs, processCpu, verdictOf, launchAll } from './e2e/lib.mjs';

// ---------- アプリが落ちたら NG（release 版があるときだけ。関門 ① はビルドの前に回すので飛ばす） ----------
const noExe = !existsSync(EXE) && 'release 版が無い';
const files = { 'a.md': '本文\n' };
// ケースの外から、アプリを強制終了する（終了コード 1）
const forceKill = (app) => execFileSync('taskkill', ['/F', '/PID', String(app.proc.pid)], { stdio: 'ignore' });

test('withApp: ケースの確かめの後でアプリが強制終了していたら、落とす', { skip: noExe }, async () => {
  await assert.rejects(
    withApp({ files }, async (app) => {
      await app.state();
      forceKill(app);
      await app.closed;
    }),
    /アプリが終わりました（終了コード 1）/,
  );
});

test('withApp: アプリが落ちた（panic）ら、落ちた内容を添えて落とす', { skip: noExe }, async () => {
  await assert.rejects(
    withApp({ files }, async (app) => {
      await app.area('core', 'panic').catch(() => {});
      await app.closed;
    }),
    /core\.panic の命令で、わざと落とした/,
  );
});

test('close: 閉じたときの終了コードが 0 でなければ、落とす（10 秒待たない）', { skip: noExe }, async () => {
  const app = await App.launch({ files });
  forceKill(app);
  await app.closed;
  const t = Date.now();
  await assert.rejects(app.close(), /アプリが終わりました（終了コード 1）/);
  assert.ok(Date.now() - t < 2000, '終わっているのに待った');
});

test('kill: 止める前にアプリが落ちていたら（describe の after）、落とす', { skip: noExe }, async () => {
  const app = await App.launch({ files });
  await app.area('core', 'panic').catch(() => {});
  await app.closed;
  await assert.rejects(app.kill(), /core\.panic/);
});

test('アプリは、JADE_E2E=1 でもユーザーの APPDATA のままなら起動しない', { skip: noExe }, () => {
  // lib.mjs を通さずに起動する（lib.mjs は APPDATA をいつも一時フォルダにする）。標準入力は閉じておく（起動してしまっても、すぐ終わる）
  const r = spawnSync(EXE, [], { env: { ...process.env, JADE_E2E: '1' }, input: '', encoding: 'utf8', timeout: 10_000, windowsHide: true });
  assert.equal(r.status, 2, `終了コード ${r.status}: ${r.stderr}`);
  assert.match(r.stderr, /APPDATA がユーザーのフォルダ/);
});

// 起動の前（beforeStart）で投げても、作った一時フォルダ（jade-e2e-*）は消す（前は start の外で投げるので残った。アプリは起動しない）
test('beforeStart が投げても、一時フォルダは消してから知らせる', async () => {
  let dir = null;
  await assert.rejects(
    App.launch({
      files,
      beforeStart: (app) => {
        dir = app.dir;
        assert.ok(existsSync(dir), '一時フォルダが無い');
        throw new Error('beforeStart の失敗');
      },
    }),
    /beforeStart の失敗/,
  );
  assert.equal(existsSync(dir), false, `一時フォルダが残った: ${dir}`);
});

test('ケースの env で APPDATA・LOCALAPPDATA・JADE_E2E は変えられない', { skip: noExe }, async () => {
  await assert.rejects(App.launch({ files, env: { APPDATA: 'C:\\' } }), /env の APPDATA は変えられません/);
});

test('同じ APPDATA で 2 つ目を起動しても、隠した窓を画面に出さず、出したことを記録する', { skip: noExe }, async () => {
  await withApp({ files }, async (app) => {
    // 2 つ目は 1 つ目に「窓を出して」と合図して終わる（single.rs）
    const r = spawnSync(EXE, [], { env: { ...process.env, APPDATA: app.appData, LOCALAPPDATA: app.appData, JADE_E2E: '1' }, input: '', timeout: 15_000, windowsHide: true });
    assert.equal(r.status, 0, `2 つ目の終了コード ${r.status}`);
    await waitUntil(() => app.outside().some((e) => e.kind === 'show'), { message: '窓を出す合図を記録しない' });
    assert.equal((await app.state()).active, true);
  });
});

test('ふつうに閉じれば、withApp・close は通る', { skip: noExe }, async () => {
  await withApp({ files }, async (app) => {
    await app.restart();
    await app.state();
  });
});

// 描いた物を読む命令は、アプリの中身が変わった後の描き直しを済ませてから読む。読まなければ、状態は変わったのに枠は前の画のままで、
//   押した所に物が無い（status の「+ ステータス」が消えた直後に「+ タグ」を押すと、前の画の位置を押して外れた）
test('中身を変えた直後に読む枠は、描き直した後の枠と同じ', { skip: noExe }, async () => {
  await withApp({ files: { '無し.md': '無しの本文\n', '空.md': '空の本文\n' } }, async (app) => {
    await app.openMemo('無し');
    await app.target('#tag-add');
    const stale = [];
    for (let i = 0; i < 6; i++) {
      // ほかのアプリで、開いていないメモにステータスを付け外しする。「+ ステータス」の有無（状態の status.add）はアプリの中身から作り、
      //   「+ タグ」の位置（描いた画）は、その後の描き直しで動く
      const add = i % 2 === 0;
      app.write('空.md', add ? '---\nstatus: active\n---\n空の本文\n' : '空の本文\n');
      //   間を置かずに状態を読み続け、中身が変わった最初の時（描き直しの前の見込みが高い）を捕まえる
      await waitUntil(async () => (await app.state()).status.add === add, { interval: 0, message: '外の書き換えを読みません' });
      const now = (await app.bounds('#tag-add'))?.visible ?? null;
      await app.send('frame');
      const drawn = (await app.bounds('#tag-add'))?.visible ?? null;
      if (JSON.stringify(now) !== JSON.stringify(drawn)) stale.push({ add, now, drawn });
    }
    assert.deepEqual(stale, []);
  });
});

// 押す所の名前で押すときは、動いている間は押さず、枠が止まってから押す（Playwright の「動いていない」の待ちにあたる）。
//   動きを付けて起動した直後は、サイドバーの行が 20 コマほど動く。重くてコマが遅いと、動き始めの位置を押して外れていた（image-paint）
test('動いている行を名前で押すと、止まった後の枠の真ん中を押す', { skip: noExe }, async () => {
  await withApp({ files: { 'a.md': '本文\n' }, motion: true, prefs: { motion: true } }, async (app) => {
    const row = 'row:memo:vault/a.md';
    await waitUntil(async () => (await app.bounds(row))?.visible, { interval: 0, message: '行が描かれません' });
    // 起動のときは、前回開いていたサイドバーを動かさずに出す（misc の e6905a6。Electron 版と同じ）ので、
    //   サイドバーを閉じて開き直し、開く動きの最中の行を押す
    await app.click('#rail-sidebar');
    await app.waitFor((s) => s.sidebar?.shown === false, { message: 'サイドバーが閉じません' });
    await app.send('click', { target: '#rail-sidebar', button: 'left', clicks: 1, mods: '' });
    await waitUntil(async () => (await app.bounds(row))?.visible, { interval: 0, message: '開き直した行が描かれません' });
    const before = (await app.bounds(row)).visible;
    // click は押した点を返す。押した直後（押す・離すの後）に描いた行の真ん中と同じなら、止まってから押した
    const at = await app.send('click', { target: row, button: 'left', clicks: 1, mods: '' });
    const [x, y, w, h] = (await app.bounds(row)).visible;
    assert.ok(Math.abs(before[0] - x) > 0.5 || Math.abs(before[2] - w) > 0.5, '開き直した直後なのに行が動いていない（テストの前提）');
    assert.deepEqual([at?.x, at?.y].map(Math.round), [x + w / 2, y + h / 2].map(Math.round), '動いている間に押しました');
  });
});

// 起動の段（GPUI の土台の作り。DirectX の装置を作る所）は、PC 全体で 1 本ずつ通す。この PC のドライバーは装置の作りを
//   プロセスをまたいで順に処理し（1 本 1.3 秒、8 本同時で 4.7 秒、24 本で 20 秒を超えた）、同時に起動しても速くならず、
//   起動の時間切れ（state の返事が無い）になっていた。lib は PC 全体で 3 本まで通す。
//   起動の経過（main.rs の trace_startup）の roots〜application に、同時にいるのは 3 本まで
test('同時に起動しても、起動の段（roots〜application）に同時にいるのは 3 本まで', { skip: noExe }, async () => {
  const apps = await launchAll(5, () => App.launch({ files }));
  try {
    const spans = apps.map((app) => {
      const lines = readFileSync(join(app.appData, 'startup-trace.log'), 'utf8').trim().split(/\r?\n/).map((l) => l.split('\t'));
      const at = (what) => Number(lines.find((l) => l[2] === what)?.[0]);
      return [at('roots'), at('application')];
    }).sort((a, b) => a[0] - b[0]);
    // 各起動の始まりの時に、段の中にいる起動の数
    const most = Math.max(...spans.map(([s]) => spans.filter(([a, b]) => a <= s && s < b).length));
    assert.ok(most <= 3, `起動の段に同時に ${most} 本いました: ${JSON.stringify(spans)}`);
  } finally {
    await Promise.all(apps.map((a) => a.kill()));
  }
});

// 同時に起動する中の 1 本が失敗しても、起動できた物を残さない（アプリを起動しない）。2026-12-12 の関門 ① で、
//   5 本を Promise.all で起動するテストの 1 本が起動に失敗し、起動できた 4 本が止められずに残って、
//   node --test が終わらず 3 時間以上ほかの会話の関門を止めた
test('launchAll: 1 本の起動が失敗したら、起動できた物をすべて止めてから、最初の失敗を投げる', async () => {
  const killed = [];
  let next = 0;
  const launch = async () => {
    const n = next++;
    // 失敗する 1 本より、ほかの起動が遅れて終わる（Promise.all なら、失敗を先に投げて、後から起動した物を誰も止めない）
    await new Promise((r) => setTimeout(r, n === 2 ? 0 : 20 + n * 10));
    if (n === 2) throw new Error('起動の時間切れ（作り物）');
    return { n, kill: async () => { killed.push(n); } };
  };
  await assert.rejects(launchAll(5, launch), /起動の時間切れ（作り物）/);
  assert.deepEqual(killed.sort(), [0, 1, 3, 4]);
});

test('launchAll: 止めるときに投げる物があっても、ほかの物を止めてから、起動の失敗を投げる', async () => {
  const killed = [];
  let next = 0;
  const launch = async () => {
    const n = next++;
    if (n === 0) throw new Error('起動の失敗（作り物）');
    return { n, kill: async () => { killed.push(n); if (n === 1) throw new Error('落ちていた（作り物）'); } };
  };
  await assert.rejects(launchAll(3, launch), /起動の失敗（作り物）/);
  assert.deepEqual(killed.sort(), [1, 2]);
});

// key は、実物のキーボードと同じく、押した出来事と離した出来事の両方を送る。GPUI は、フォーカスのあるボタンを
//   Enter・Space で押すとき、離した出来事でクリックを起こす（押した出来事だけでは、ボタンが押せなかった。settings の係が見つけた）。
//   この枝のアプリには、離した出来事で動く所がまだ無いので、窓に届いた離した出来事の数（状態の key_ups）で見る
test('key は、キーごとに、離した出来事も窓へ送る', { skip: noExe }, async () => {
  await withApp({ files }, async (app) => {
    const before = (await app.state()).key_ups;
    await app.key('Ctrl+,');
    await app.key('Escape');
    await app.send('key', { keys: 'down up' }); // 1 つの命令で 2 つのキー
    assert.equal((await app.state()).key_ups - before, 4);
  });
});

// 起動の段ごとの時間切れ（lib の startLimit）。GPUI の土台の作り（起動の経過が roots の後で止まっている間）は、ドライバーの
//   順番待ちで、鍵を持たない起動（ほかの会話の、古い lib での E2E など）とも取り合うので長めに待つ。ほかの段は短く切る
test('起動の段ごとの時間切れ: GPUI の土台の作りの間だけ長く待つ', () => {
  assert.equal(startLimit('roots'), 60_000);
  for (const stage of [null, 'main', 'migrate', 'application', 'open_window', 'first_frame']) assert.equal(startLimit(stage), 20_000, String(stage));
});

// ---------- 起動の鍵（lib の tryStartLock）。アプリを起動しない ----------
// 鍵の場所（一時フォルダの中の、このテストだけの場所）
// 親のフォルダは、ファイルの終わりにまとめて消す（消さないと、回すたびに jade-e2e-lock-test-* が 21 個増えた。tools\temp-leak-check.mjs）
const lockParents = [];
const lockAt = () => {
  const parent = mkdtempSync(join(tmpdir(), 'jade-e2e-lock-test-'));
  lockParents.push(parent);
  return join(parent, 'lock');
};
after(() => {
  for (const d of lockParents) rmSync(d, { recursive: true, force: true });
});
// 終わったプロセスの番号（古い鍵の持ち主にする）
const deadPid = () => spawnSync(process.execPath, ['-e', '0']).pid;

test('起動の鍵: 空いていれば取り、持ち主を書く', () => {
  const lock = lockAt();
  assert.equal(tryStartLock(lock), true);
  assert.equal(readFileSync(join(lock, 'owner'), 'utf8'), String(process.pid));
  assert.equal(tryStartLock(lock), false, '持っている鍵をもう一度取れた');
  rmSync(lock, { recursive: true });
});

test('起動の鍵: ほかが消している途中のフォルダ（EPERM）は、空いていないとみなす（投げない）', () => {
  // Windows は、ほかのプロセスが消している途中のフォルダを作ろうとすると EPERM を返す（まとめの枝の -Repeat 3 で、shape の describe が丸ごと落ちた）
  const eperm = Object.assign(new Error('EPERM'), { code: 'EPERM' });
  assert.equal(tryStartLock(lockAt(), { mkdirSync: () => { throw eperm; } }), false);
  // 作った直後に消され、持ち主を書けないときも、取れなかったとみなす
  const enoent = Object.assign(new Error('ENOENT'), { code: 'ENOENT' });
  assert.equal(tryStartLock(lockAt(), { mkdirSync: () => {}, writeFileSync: () => { throw enoent; } }), false);
  // 知らない失敗は投げる（黙って待ち続けない）
  const eacces = Object.assign(new Error('EACCES'), { code: 'EACCES' });
  assert.throws(() => tryStartLock(lockAt(), { mkdirSync: () => { throw eacces; } }), /EACCES/);
});

test('起動の鍵: 持ち主のプロセスが終わった鍵は外し、次に取れる（起動が詰まらない）', () => {
  const lock = lockAt();
  mkdirSync(lock);
  writeFileSync(join(lock, 'owner'), String(deadPid()));
  assert.equal(tryStartLock(lock), false, '1 回目は外すだけ');
  assert.equal(existsSync(lock), false, '持ち主の終わった鍵が残っている');
  assert.equal(tryStartLock(lock), true);
  rmSync(lock, { recursive: true });
});

// 持ち主の書かれていない鍵（owner が無い・中身が空・番号でない）は、作ってから少したてば外す。前は owner を読めないと
//   外す決まりに届かず、鍵の場所が 1 つ、いつまでも塞がったままだった（3 つとも塞がると、どの起動も 300 秒待って落ちる）。
//   こうなる道: 鍵を作った直後、owner を書く前（書いている途中）に、起動する側の node が止められた。2026-11-30 17:54 に、
//   中身の空の owner を持つ鍵が見つかった
test('起動の鍵: 持ち主の書かれていない古い鍵（owner が無い・空・番号でない）は外し、次に取れる', () => {
  const old = (Date.now() - 10 * 60_000) / 1000;
  for (const [name, owner] of [['owner が無い', null], ['owner が空', ''], ['owner が番号でない', 'x']]) {
    const lock = lockAt();
    mkdirSync(lock);
    if (owner !== null) writeFileSync(join(lock, 'owner'), owner);
    utimesSync(lock, old, old);
    if (owner !== null) utimesSync(join(lock, 'owner'), old, old);
    assert.equal(tryStartLock(lock), false, `${name}: 1 回目は外すだけ`);
    assert.equal(existsSync(lock), false, `${name}: 古い鍵が残っている`);
    assert.equal(tryStartLock(lock), true, `${name}: 外した後に取れない`);
    rmSync(lock, { recursive: true });
  }
});

test('起動の鍵: 作ったばかりで持ち主をまだ書いていない鍵は、外さない（ほかの起動が取った直後）', () => {
  const lock = lockAt();
  mkdirSync(lock);
  assert.equal(tryStartLock(lock), false);
  assert.equal(existsSync(lock), true, '作ったばかりの鍵を外した');
  rmSync(lock, { recursive: true });
});

test('起動の鍵: 持ち主を書けなかったら、自分で作った鍵のフォルダを消す（持ち主の無い鍵を残さない）', () => {
  const lock = lockAt();
  const eio = Object.assign(new Error('EIO'), { code: 'EIO' });
  assert.equal(tryStartLock(lock, { writeFileSync: () => { throw eio; } }), false);
  assert.equal(existsSync(lock), false, '持ち主の無い鍵のフォルダが残った');
});

test('起動の鍵: 外す・古い鍵を消すときに、ほかのプロセスが鍵を見ていて消せなくても（EPERM・EBUSY）、投げない', async () => {
  // 2026-11-30: main の関門 ④（PC が静かな状態）で、block-cut の describe が
  //   「EPERM, Permission denied: …\\jade-e2e-start.lock.0」で落ちた。鍵を外す rmSync が、ほかの起動が owner を読んでいる瞬間に当たると、
  //   Windows は EPERM を返す。消せなかった鍵は、持ち主が終われば、次に見た側が古い鍵として外す
  const lib = await import('./e2e/lib.mjs');
  assert.equal(typeof lib.releaseStartLock, 'function', 'lib に releaseStartLock が無い');
  for (const code of ['EPERM', 'EBUSY', 'ENOTEMPTY']) {
    const err = Object.assign(new Error(code), { code });
    // 外す: 消せなくても投げない（false を返す）
    assert.equal(lib.releaseStartLock(lockAt(), { rmSync: () => { throw err; } }), false, `${code} で投げた`);
    // 古い鍵を消す: 消せなくても投げず、取れなかったとみなす
    const lock = lockAt();
    mkdirSync(lock);
    writeFileSync(join(lock, 'owner'), String(deadPid()));
    assert.equal(tryStartLock(lock, { rmSync: () => { throw err; } }), false, `古い鍵を消すときの ${code} で投げた`);
    rmSync(lock, { recursive: true });
  }
  // ふつうに外せたら true
  const lock = lockAt();
  assert.equal(tryStartLock(lock), true);
  assert.equal(lib.releaseStartLock(lock), true);
  assert.equal(existsSync(lock), false, '外した鍵が残っている');
});

// E2E の窓は、PC のモニター（数・主のモニター・倍率）によらず、決まった倍率（1.25）と大きさ（1280×800）で描く。
//   前は主のモニターの倍率で描き、2026-12-02 01:15 にモニターを 1 台外して主のモニターが 125% から 100% になると、同じビルドの
//   E2E が 6 件落ちた（shape の 5 件・svg-viewer-memory。期待の許し幅が 1.25 倍の 1 画素＝0.8px で書いてある）。
//   ケースや回しが JADE_E2E_SCALE を渡せば、その倍率で描く（100% の画面での見え方を確かめるとき）
test('E2E の窓は、モニターによらず倍率 1.25・1280×800 で描き、JADE_E2E_SCALE で変えられる', { skip: noExe }, async () => {
  await withApp({ files: { 'a.md': '本文\n' } }, async (app) => {
    const s = await app.state();
    assert.deepEqual({ scale: s.scale, viewport: s.viewport }, { scale: 1.25, viewport: [1280, 800] });
  });
  await withApp({ files: { 'a.md': '本文\n' }, env: { JADE_E2E_SCALE: '1' } }, async (app) => {
    const s = await app.state();
    assert.deepEqual({ scale: s.scale, viewport: s.viewport }, { scale: 1, viewport: [1280, 800] });
  });
  // 画面に収まらない大きさ（1920×1080 の画面で 1.5 倍の 1280×800 は 1920×1200 画素）でも、窓を縮めない。
  //   前は Windows が画面の大きさに縮め、1280×727 になった（E2E の結果がモニターの大きさで変わる）
  await withApp({ files: { 'a.md': '本文\n' }, env: { JADE_E2E_SCALE: '1.5' } }, async (app) => {
    const s = await app.state();
    assert.deepEqual({ scale: s.scale, viewport: s.viewport }, { scale: 1.5, viewport: [1280, 800] });
  });
  // 倍率の書き間違い（'125%' など）は、黙ってモニターの倍率に戻さず、起動の前に止める
  await assert.rejects(withApp({ files: { 'a.md': '本文\n' }, env: { JADE_E2E_SCALE: '125%' } }, async () => {}), /JADE_E2E_SCALE は 0\.5〜4 の数/);
});

// ---------- 全部の回しの枠（lib の takeRunSlot）。本物の枠（%TEMP%\jade-e2e-run.lock.N）でなく、テストだけの場所で ----------
test('全部の回しの枠: 空いていれば取り、持ち主と何の回しかを書く。返す関数で外す', async () => {
  const locks = [lockAt(), lockAt()];
  const release = await takeRunSlot('E2E の全部（試し）', { locks, log: () => {} });
  assert.equal(readFileSync(join(locks[0], 'owner'), 'utf8'), String(process.pid));
  assert.equal(readFileSync(join(locks[0], 'what'), 'utf8'), 'E2E の全部（試し）');
  assert.match(describeLocks(locks), /プロセス \d+（生きている・\d+ 秒前から持っている・E2E の全部（試し））[\s\S]*空き/);
  release();
  release(); // 2 回呼んでもよい
  assert.equal(existsSync(locks[0]), false, '外した枠が残っている');
});

test('全部の回しの枠: 埋まっていれば待ち、待っている間は誰が持っているかを出し、上限で、持ち主を添えて落とす', async () => {
  // 生きているほかのプロセスが、枠を 1 つ持つ
  const other = spawn(process.execPath, ['-e', 'setTimeout(() => {}, 60000)']);
  try {
    const lock = lockAt();
    mkdirSync(lock);
    writeFileSync(join(lock, 'what'), 'ほかの回し');
    writeFileSync(join(lock, 'owner'), String(other.pid));
    const logs = [];
    await assert.rejects(
      takeRunSlot('E2E の全部（試し）', { locks: [lock], wait: 1200, notice: 400, log: (s) => logs.push(s) }),
      (e) => /枠が .* 分空きません/.test(e.message) && e.message.includes(`プロセス ${other.pid}（生きている`) && e.message.includes('ほかの回し'),
    );
    assert.ok(logs.length >= 2, `待っている間の知らせが無い（${logs.length} 回）`);
    assert.match(logs[0], /空くのを待っています/);
    rmSync(lock, { recursive: true });
  } finally {
    other.kill();
  }
});

test('全部の回しの枠: 持ち主のプロセスが終わった枠は外して取る（落ちた回が枠を持ち続けない）', async () => {
  const lock = lockAt();
  mkdirSync(lock);
  writeFileSync(join(lock, 'owner'), String(deadPid()));
  const release = await takeRunSlot('E2E の全部（試し）', { locks: [lock], wait: 5000, log: () => {} });
  assert.equal(readFileSync(join(lock, 'owner'), 'utf8'), String(process.pid));
  release();
});

// ---------- 残った一時フォルダの掃除・時間切れの見立て ----------
test('一時フォルダの掃除: 持ち主の終わった物と、持ち主の書かれていない古い物だけを消す（動いている回の物・鍵は消さない）', () => {
  const root = mkdtempSync(join(tmpdir(), 'jade-sweep-test-'));
  const make = (name, owner, old = false) => {
    const dir = join(root, name);
    mkdirSync(join(dir, 'appdata'), { recursive: true });
    if (owner !== null) writeFileSync(join(dir, 'owner'), String(owner));
    if (old) utimesSync(dir, (Date.now() - 13 * 3600_000) / 1000, (Date.now() - 13 * 3600_000) / 1000);
    return dir;
  };
  const dead = make('jade-e2e-dead', deadPid());
  const live = make('jade-e2e-live', process.pid, true);
  const oldNoOwner = make('jade-e2e-old', null, true);
  const newNoOwner = make('jade-e2e-new', null);
  const lock = make('jade-e2e-start.lock.0', null, true);
  const other = make('other-dir', null, true);
  assert.equal(sweepTempDirs({ root }), 2);
  assert.deepEqual(
    [dead, live, oldNoOwner, newNoOwner, lock, other].map((d) => existsSync(d)),
    [false, true, false, true, true, true],
    '消した物・残した物が違う（持ち主の終わった物・持ち主の無い古い物だけを消す）',
  );
  rmSync(root, { recursive: true });
});

// 時間切れの見立ては、測る間（PowerShell の起動と 1 秒の測り、合わせて 3 秒ほど）も、テストのプロセスの event loop を止めない。
//   前は execFileSync で測り、命令の時間切れのたびに 3 秒余り止まった。重いときほど時間切れが増え、ほかのアプリの命令の
//   時間切れ・待ちまで遅らせた（2026-12-02 のレビュー。motion が main より毎回約 20 秒遅かった）
test('時間切れの見立ては、CPU を測る間も event loop を止めない', async () => {
  const idle = spawn(process.execPath, ['-e', 'setTimeout(() => {}, 60000)']);
  try {
    const app = Object.assign(Object.create(App.prototype), { exited: null, proc: { pid: idle.pid }, lastReplyAt: Date.now() - 12_000 });
    let gap = 0;
    let last = Date.now();
    const tick = setInterval(() => {
      gap = Math.max(gap, Date.now() - last);
      last = Date.now();
    }, 50);
    const text = await app.diagnose();
    clearInterval(tick);
    gap = Math.max(gap, Date.now() - last);
    assert.match(text, /アプリは生きている/);
    assert.ok(gap < 500, `見立ての間に event loop が ${gap}ms 止まった`);
  } finally {
    idle.kill();
  }
});

// 起動し直す途中（前のプロセスが終わり、新しいプロセスを起こす前）に送った命令は、待たずに断る。前は、終わった前のプロセスに
//   書いて、返事を 10 秒（COMMAND_TIMEOUT）待ち、続けて見立てで 3 秒止まった（motion の restartDrawing。1 回につき 13 秒の無駄）
test('起動し直す途中、新しいプロセスを起こす前に送った命令は、待たずに断る', { skip: noExe }, async () => {
  const app = await App.launch({ files });
  try {
    await app.close({ keep: true });
    const starting = app.start();
    const t = Date.now();
    await assert.rejects(app.send('frame'), /アプリは終了しています/);
    assert.ok(Date.now() - t < 2000, `断るまでに ${Date.now() - t}ms 待った`);
    await starting;
    await app.state();
  } finally {
    await app.kill().catch(() => {});
    await app.cleanup();
  }
});

// ケースのプロセスが止められたら（止まりの見張りが回しを止めたとき・ケースの時間切れ）、固まったアプリも残らずに終わる。
//   アプリは、標準入力が閉じたら終わるが、その処理は画面のスレッドで動くので、固まったアプリは閉じても終わらない。
//   それでも残らないのは、node（libuv）が、起こした子のプロセスを job（閉じたら中のプロセスを止める）に入れるため。
//   ここでは、アプリのプロセスを一時停止して（どのスレッドも動かない）、固まったアプリの代わりにする。
//   アプリを job の外で起こす形（detached など）に変えると、ここで落ちる（2026-12-02 のレビューの心配を、実際に確かめた）
test('ケースのプロセスが止められたら、固まった（一時停止した）アプリも終わる', { skip: noExe }, async () => {
  const libUrl = new URL('./e2e/lib.mjs', import.meta.url).href;
  const caseScript = `const { App } = await import(${JSON.stringify(libUrl)});
const app = await App.launch({ files: { 'a.md': 'x' } });
await app.state();
console.log('app ' + app.proc.pid + ' ' + app.dir);
setInterval(() => {}, 1000);`;
  const kase = spawn(process.execPath, ['--input-type=module', '-e', caseScript], { stdio: ['ignore', 'pipe', 'inherit'] });
  const alive = (p) => {
    try {
      process.kill(p, 0);
      return true;
    } catch {
      return false;
    }
  };
  let pid = null;
  let appDir = null;
  try {
    pid = await new Promise((resolve, reject) => {
      let out = '';
      kase.stdout.on('data', (d) => {
        out += d;
        const m = /app (\d+) (.+)\r?\n/.exec(out);
        if (m) {
          appDir = m[2].trim();
          resolve(Number(m[1]));
        }
      });
      kase.on('exit', (c) => reject(new Error(`ケースのプロセスが、アプリを起こす前に終わった（${c}）`)));
    });
    // アプリを一時停止する（NtSuspendProcess）。標準入力が閉じても、もう何もしない
    const suspend = `Add-Type -Name N -Namespace W -MemberDefinition '[DllImport("ntdll.dll")] public static extern int NtSuspendProcess(System.IntPtr h);'; [W.N]::NtSuspendProcess((Get-Process -Id ${pid}).Handle)`;
    assert.equal(execFileSync('powershell', ['-NoProfile', '-Command', suspend], { encoding: 'utf8' }).trim(), '0', '一時停止できない');
    execFileSync('taskkill', ['/F', '/PID', String(kase.pid)], { stdio: 'ignore' });
    await waitUntil(() => !alive(pid), { timeout: 5000, message: 'ケースのプロセスを止めても、固まったアプリが残った' });
  } finally {
    if (kase.exitCode === null) kase.kill();
    if (pid && alive(pid)) execFileSync('taskkill', ['/F', '/PID', String(pid)], { stdio: 'ignore' });
    // ケースのプロセスを止めたので、ケースの一時フォルダ（jade-e2e-*）は誰も消さない。ここで消す（消さないと、回すたびに 1 個残った。
    //   2026-12-06。tools/temp-leak-check.mjs）。アプリが終わった直後は、つかまれていることがあるので、数回やり直す
    if (appDir) rmSync(appDir, { recursive: true, force: true, maxRetries: 20, retryDelay: 250 });
  }
});

test('時間切れの見立て: 1 秒の間にプロセスが使った CPU を測る（動いている・止まっている、を分ける）', async () => {
  const busy = spawn(process.execPath, ['-e', 'for(;;){}']);
  const idle = spawn(process.execPath, ['-e', 'setTimeout(() => {}, 60000)']);
  try {
    const [b, i] = await Promise.all([processCpu(busy.pid), processCpu(idle.pid)]);
    assert.ok(b && b.ms >= 200, `回り続けるプロセスの CPU が少ない（${b?.ms}ms）`);
    assert.ok(i && i.ms < 20, `待っているだけのプロセスの CPU が多い（${i?.ms}ms）`);
    assert.ok(Number.isFinite(b.load), 'PC の CPU の重さを読めない');
    assert.equal(await processCpu(deadPid()), null, '終わったプロセスで値を返した');
    // 見立ての文: 動いているアプリは「重くて間に合わなかった」、止まっているアプリは「返事をしなくなった」
    const appOf = (pid) => Object.assign(Object.create(App.prototype), { exited: null, proc: { pid }, lastReplyAt: Date.now() - 12_000 });
    assert.match(await appOf(busy.pid).diagnose(), /重くて間に合わなかった見込み（アプリは生きている・最後の返事から 1\d\.\d 秒/);
    // 止まっているアプリは、PC の重さで文が変わる（下の verdictOf のテスト）
    assert.match(await appOf(idle.pid).diagnose(), /アプリが返事をしなくなった（固まった）見込み|アプリに CPU が回っていない/);
    // 返事がすぐ前に来ているなら、アプリは動いている（関門 ② で、返事をしているのに「固まった」と出た。条件が満たされないだけ）
    assert.match(await Object.assign(appOf(idle.pid), { lastReplyAt: Date.now() }).diagnose(), /アプリは返事をしている/);
    assert.equal(verdictOf(300, 100), '重くて間に合わなかった見込み');
    assert.equal(verdictOf(0, 30), 'アプリが返事をしなくなった（固まった）見込み');
    assert.match(verdictOf(16, 100), /PC の CPU が埋まっていて、アプリに CPU が回っていない/);
  } finally {
    busy.kill();
    idle.kill();
  }
});

// E2E の窓は、本物のマウスの位置・修飾キー・CapsLock を読まない。起動の直後（マウスの出来事を流す前）は、マウスは窓の外
//   （-10000）、修飾キーは押していない。前は、窓を作るときに本物のマウスの位置（GetCursorPos）を窓の中の位置として使い、
//   E2E の結果が、PC のマウスの置き場所で変わりえた（2026-12-02 の洗い出し）
test('E2E の窓は、起動の直後、本物のマウスの位置・修飾キーを使わない（マウスは窓の外、修飾キーは押していない）', { skip: noExe }, async () => {
  await withApp({ files: { 'a.md': '本文\n' } }, async (app) => {
    const s = await app.state();
    assert.deepEqual({ mouse: s.mouse, modifiers: s.modifiers }, { mouse: [-10000, -10000], modifiers: { control: false, alt: false, shift: false, platform: false } });
    // 流した出来事の位置には動く
    await app.mouse('move', 100, 200);
    assert.deepEqual((await app.state()).mouse, [100, 200]);
  });
});

// 描いた字の記録（painted の glyphs[].font）は、その字の文字（text）も持つ。字の突き合わせの道具（tools/parity-text）が、
//   場所だけでなく文字で、Electron 版の字の箱と合わせるため（細い字「・」や入力欄で、隣の字を拾っていた）
test('描いた字は、その字の文字を持つ（題の欄の字を左から並べると、メモの題になる）', { skip: noExe }, async () => {
  await withApp({ files: { '手順書.md': '# 手順書\n本文\n' } }, async (app) => {
    await app.openMemo('手順書');
    // 描いた物の記録には、上に重なった物に隠れた字も入る（題の欄の下の、本文の 16px の字）。題の字（欄の中でいちばん大きい字）だけを見る
    const all = (await app.painted('#title-field')).glyphs.filter((g) => g.font);
    const size = Math.max(...all.map((g) => g.font.size));
    const glyphs = all.filter((g) => g.font.size === size).sort((a, b) => a.bounds[0] - b.bounds[0]);
    assert.equal(glyphs.map((g) => g.font.text ?? '?').join(''), '手順書');
  });
});

test('Electron 版のキーの書き方を、GPUI の書き方にする', () => {
  assert.equal(gpuiKey('Ctrl+Shift+P'), 'ctrl-shift-p');
  assert.equal(gpuiKey('Enter'), 'enter');
  assert.equal(gpuiKey('ArrowUp'), 'up');
  assert.equal(gpuiKey('Alt+ArrowLeft'), 'alt-left');
  assert.equal(gpuiKey('F5'), 'f5');
  assert.equal(gpuiKey('Ctrl+Shift+]'), 'ctrl-shift-]');
  assert.equal(gpuiKey('Ctrl+End'), 'ctrl-end');
  assert.throws(() => gpuiKey('Hyper+A'), /知らない修飾キー/);
  assert.throws(() => gpuiKey('Ctrl+Tabbb'), /知らないキー/);
});

// known が返す本体を、node:test の t の代わりの物で回す
async function runKnown(body, failsAt = '出ない') {
  const notes = [];
  const t = { diagnostic: (m) => notes.push(m), skip: () => notes.push('skip') };
  await known('理由', failsAt, body)(t);
  return notes;
}

test('known: 落ちる所で落ちれば通り、理由を知らせる', async () => {
  const notes = await runKnown(async () => {
    throw new Error('メニューが出ない（2000ms）');
  });
  assert.equal(notes.length, 1);
  assert.match(notes[0], /^落ちると分かっている（理由）: メニューが出ない/);
});

test('known: 通ってしまったら落とす（直ったのに印が残るのを止める）', async () => {
  await assert.rejects(runKnown(async () => {}), /印（known: 理由）があるのに通りました/);
});

test('known: 落ちる所と違う所で落ちたら落とす', async () => {
  await assert.rejects(
    runKnown(async () => {
      throw new Error('起動して一覧を読み終える（20000ms）');
    }),
    /落ちると分かっている所（「出ない」）と違う所で落ちました/,
  );
});

test('known: 理由と落ちる所を書かなければ、書いた時点で落とす', () => {
  assert.throws(() => known('理由', async () => {}), /known\('理由', '落ちる所', 本体\)/);
});
