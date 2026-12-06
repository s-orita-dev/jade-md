// Electron 版 Jade の更新の判断（main/updates.js の check と prepare）を、Electron の外で、本物のコードのまま動かす。
// check.ps1 が「古い版の役（Electron 版）が、共有フォルダの Jade-latest.json を見て、どのインストーラーを、どの引数で起こすか」を
// 確かめるのに使う。インストーラーは起こさない（起こすのは check.ps1。隠したデスクトップで起こすため）。
//
//   node tools/dist/electron-update.js <Electron 版のリポジトリ> <共有フォルダ> <今の版> <手元の置き場所> [--relaunch]
//
// 出すもの（標準出力に JSON 1 行）:
//   { ok: true, version, current, manual, installer（手元に写したインストーラー）, args（Electron 版が渡す引数）}
//   { ok: false, error }（check・prepare が投げた例外の文。Electron 版では、この文を画面の下に出して、入れ替えない）
'use strict';
const path = require('path');
const Module = require('module');

const [repo, share, current, userData, ...rest] = process.argv.slice(2);
const relaunch = rest.includes('--relaunch');

// updates.js が使う electron の app だけを差し替える（ほかは使わない）。
// installed() は KM_TEST_UPDATE_INSTALLED（Electron 版の自動テストと同じ印）で、インストーラーで入れたものとして扱う
process.env.KM_TEST_UPDATE_INSTALLED = '1';
const app = {
  getVersion: () => current,
  getPath: (name) => {
    if (name !== 'userData') throw new Error(`知らない getPath: ${name}`);
    return userData;
  },
  getName: () => 'JadeTest',
  isPackaged: true,
};
const resolve = Module._resolveFilename;
Module._resolveFilename = function (request, ...args) {
  if (request === 'electron') return 'electron-stub';
  return resolve.call(this, request, ...args);
};
require.cache['electron-stub'] = { id: 'electron-stub', filename: 'electron-stub', loaded: true, exports: { app } };

const updates = require(path.join(repo, 'main', 'updates.js'));

(async () => {
  try {
    const found = await updates.check(share);
    if (!found.version || found.manual) {
      console.log(JSON.stringify({ ok: true, ...found }));
      return;
    }
    await updates.prepare();
    // prepare は、確認先のインストーラーを userData\updates に同じ名前で写す（copyInstaller）
    const info = JSON.parse(require('fs').readFileSync(path.join(share, 'Jade-latest.json'), 'utf8').replace(/^﻿/, ''));
    const installer = path.join(userData, 'updates', path.basename(String(info.file)));
    console.log(JSON.stringify({ ok: true, ...found, installer, args: updates.installerArgs(relaunch) }));
  } catch (e) {
    console.log(JSON.stringify({ ok: false, error: e.message }));
  }
})();
