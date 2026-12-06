// 表のセルで打っている間に、ほかのアプリがファイルを消す・名前を変えても、タブを閉じず、打った字を失わない
//   （未保存の本文があるときと同じ扱い）。前は、セルの字は本文に入っていないので未保存とみなされず、タブが閉じて打った字が消えた
//   （main でも同じ。2026-12-02 のレビューで見つかった）
import assert from 'node:assert/strict';
import { renameSync, rmSync } from 'node:fs';
import { join } from 'node:path';
import { describe, it, withApp, X } from '../lib.mjs';

const DOC = '前\n\n| 列あ | 列い |\n|---|---|\n| 日本 | 語 |\n\n後\n';

async function typeInCell(app) {
  await app.openMemo('メモ');
  await app.select(DOC.length);
  await app.send('frame');
  const cells = (await app.state()).editing.cells;
  const last = Math.max(...Object.keys(cells).map((k) => Number(k.split(':')[0])));
  const a = cells[`${last}:0`];
  await app.clickAt(a[0] + a[2] / 2, a[1] + a[3] / 2);
  await app.send('frame');
  assert.ok((await app.state()).editing.cell, 'セルの編集に入らない');
  await app.key('End');
  await app.type('打');
}

describe('（jade-rs）表のセルで打っている間に、ファイルが外で消える・名前が変わる', () => {
  for (const [name, change] of [
    ['消える', (app) => rmSync(join(app.vault, 'メモ.md'))],
    ['名前が変わる', (app) => renameSync(join(app.vault, 'メモ.md'), join(app.vault, '改名.md'))],
  ]) {
    it(`（jade-rs）ファイルが${name}と、タブを閉じず、打った字は Enter でセルに入る`, () =>
      withApp({ files: { 'メモ.md': DOC, '別.md': '別\n' } }, async (app) => {
        await typeInCell(app);
        change(app);
        // 一覧に読み直しが届くまで待つ（消えたメモは一覧から外れる）
        await app.waitFor((s) => !(s.files?.list ?? []).includes?.('vault/メモ.md'), { timeout: 8000 }).catch(() => {});
        await new Promise((r) => setTimeout(r, 3000));
        const mid = await app.state();
        assert.equal(mid.doc?.file, X('vault/メモ.md', null), `タブが閉じた（出しているメモ: ${mid.doc?.file}）`);
        await app.key('Enter');
        await app.send('frame');
        const s = await app.state();
        assert.ok(s.doc.text.includes('| 日本打 |'), `打った字がセルに入らない: ${JSON.stringify(s.doc.text)}`);
        assert.equal(s.doc.dirty, true, '打ったのに未保存にならない');
      }));
  }
});
