// tools/dist/installer.json（Electron 版 Jade の package.json から写したインストーラーの設定）と、
// tools/dist/package.json・package-lock.json（electron-builder の版）が、Electron 版とずれていないかを見る。
// Electron 版のリポジトリ（環境変数 JADE_ELECTRON_REPO、無ければ main の隣の Jade）が無い PC（CI）では、Electron 版との比べは飛ばす。
import test from 'node:test';
import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { execFileSync } from 'node:child_process';

const dist = join(dirname(fileURLToPath(import.meta.url)), 'dist');
const readJson = (p) => JSON.parse(readFileSync(p, 'utf8'));
const mine = readJson(join(dist, 'installer.json'));
const distPkg = readJson(join(dist, 'package.json'));
const lock = readJson(join(dist, 'package-lock.json'));

// main を開いたフォルダ（作業ツリーでも同じ場所）の隣の Jade
// git の外（zip で落とした公開のソースなど）では、main の場所が分からないので null（比べを飛ばす）。
// それ以外の git の失敗（git が無い、safe.directory で断られる など）は飛ばさずに落とす（ずれを見逃して通らないように）
function electronRepo() {
  if (process.env.JADE_ELECTRON_REPO) return process.env.JADE_ELECTRON_REPO;
  let common;
  try {
    common = execFileSync('git', ['-C', dist, 'rev-parse', '--path-format=absolute', '--git-common-dir'], {
      encoding: 'utf8',
      stdio: ['ignore', 'pipe', 'pipe'],
    }).trim();
  } catch (e) {
    if (/not a git repository/i.test(String(e.stderr ?? ''))) return null;
    throw e;
  }
  return join(dirname(resolve(dirname(common))), 'Jade');
}
const repo = electronRepo();
const hasElectron =
  repo !== null && existsSync(join(repo, 'package.json')) && existsSync(join(repo, 'node_modules', 'electron', 'package.json'));
const skip = hasElectron ? false : `Electron 版のリポジトリが無いので飛ばした（${repo ?? 'git の外なので場所が分からない'}。JADE_ELECTRON_REPO で指せる）`;

test('electron-builder は版を固定して入れている（package.json と lock が同じ）', () => {
  const v = distPkg.devDependencies['electron-builder'];
  assert.match(v, /^\d+\.\d+\.\d+$/, '範囲指定（^ ~）にしない。署名したインストーラーの作り方が、版で変わらないように');
  assert.equal(lock.packages['node_modules/electron-builder'].version, v);
});

// installer.nsh は NSIS のスクリプトで JSON を読めないので、日本語の説明の文を写して持っている
test('installer.nsh の日本語の説明の文は installer.json と同じで、英語の説明の文には日本語の字が無い', () => {
  const nsh = readFileSync(join(dist, 'installer.nsh'), 'utf8');
  assert.equal(/^!define JADE_DESCRIPTION_JA "(.*)"\r?$/m.exec(nsh)?.[1], mine.description);
  assert.match(mine.descriptionEn, /^[\x20-\x7e—]+$/);
});

test('installer.json は Electron 版の package.json の build と同じ値', { skip }, () => {
  const e = readJson(join(repo, 'package.json'));
  const b = e.build;
  assert.equal(mine.appId, b.appId);
  assert.equal(mine.productName, b.productName);
  assert.equal(mine.description, e.description);
  assert.equal(mine.author, e.author);
  assert.equal(mine.win.artifactName, b.win.artifactName);
  assert.deepEqual(mine.nsis, b.nsis);
});

test('electron の版と electron-builder の版が Electron 版と同じ', { skip }, () => {
  const electron = readJson(join(repo, 'node_modules', 'electron', 'package.json')).version;
  const builder = readJson(join(repo, 'node_modules', 'electron-builder', 'package.json')).version;
  assert.equal(mine.electronVersion, electron);
  assert.equal(distPkg.devDependencies['electron-builder'], builder);
});
