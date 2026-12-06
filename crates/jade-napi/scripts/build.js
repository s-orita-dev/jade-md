// jade-napi を release でビルドし、できた DLL を jade_napi.node としてこのフォルダに置く
'use strict';

const { execFileSync } = require('child_process');
const fs = require('fs');
const path = require('path');

const pkgDir = path.join(__dirname, '..');
const workspace = path.join(pkgDir, '..', '..');

execFileSync('cargo', ['build', '--release', '-p', 'jade-napi'], { cwd: workspace, stdio: 'inherit' });

const names = { win32: 'jade_napi.dll', darwin: 'libjade_napi.dylib', linux: 'libjade_napi.so' };
const name = names[process.platform];
if (!name) throw new Error(`この OS には対応していません: ${process.platform}`);
const src = path.join(workspace, 'target', 'release', name);
const dest = path.join(pkgDir, 'jade_napi.node');
fs.copyFileSync(src, dest);
console.log(`${dest} を置きました`);
