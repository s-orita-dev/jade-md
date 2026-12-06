// jade-core の N-API モジュールを読む（npm run build で、この隣に jade_napi.node を置く）
'use strict';

const path = require('path');

const file = path.join(__dirname, 'jade_napi.node');
try {
  module.exports = require(file);
} catch (e) {
  // 作り忘れのときに、原因が分かる文にして投げ直す（元のエラーは cause に残す）
  throw new Error(`${file} を読めませんでした。crates/jade-napi で npm run build を実行してください`, { cause: e });
}
