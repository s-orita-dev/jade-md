// vault-write-lint.mjs（保存の列の外で Vault を書く・動かす・消す呼び出しを止める）を、実例と、止めてはいけない形で確かめる
import test from 'node:test';
import assert from 'node:assert/strict';
import { findOutsideQueue } from './vault-write-lint.mjs';

// save-async の 1 人目のレビューの重要 1 の実例（app/folder_ops.rs の rename_folder。列の外でフォルダの名前を変え、
//   列で待っている保存が古い場所に作り直した）
const RENAME_FOLDER_BEFORE = `
    fn rename_folder(&mut self, from: &str, to: &str, cx: &mut Context<Self>) -> Result<(), String> {
        let src = self.real_path(from).ok_or("x")?;
        let dest = self.real_path(to).ok_or("x")?;
        std::fs::rename(&src, &dest)
            .map_err(|e| format!("フォルダを名前変更できませんでした。\\n{e}"))?;
        Ok(())
    }
`;

const RENAME_FOLDER_AFTER = `
    fn rename_folder(&mut self, from: &str, to: &str, cx: &mut Context<Self>) -> Result<(), String> {
        let renamed = crate::save_queue::write(move || {
            std::fs::rename(&job_src, &job_dest)
                .map(|()| crate::save_queue::record_move(&job_src, Some(&job_dest)))
        });
        Ok(())
    }
`;

test('列の外でフォルダの名前を変える（重要 1 の実例）は止める', () => {
  const found = findOutsideQueue(RENAME_FOLDER_BEFORE);
  assert.equal(found.length, 1);
  assert.match(found[0][1], /std::fs::rename/);
});

test('保存の列（save_queue::write の中）で変えるのは止めない', () => {
  assert.deepEqual(findOutsideQueue(RENAME_FOLDER_AFTER), []);
});

test('列の中を出た後の呼び出しは止める（括弧の深さで、列の中の範囲を決める）', () => {
  const src = `
        let a = crate::save_queue::write(move || {
            crate::history_move::save_memo(&p, None, "x", None, false, false)
        });
        crate::delete::move_to_trash(&path);
`;
  const found = findOutsideQueue(src);
  assert.equal(found.length, 1);
  assert.match(found[0][1], /move_to_trash/);
});

test('メモを書く口・取り込みと一括の 1 件も、列の外なら止める', () => {
  for (const call of ['crate::history_move::save_memo(&p, None, "", None, false, false);', 'super::import_apply::apply_one(&j[i], h, &mut one);', 'write_one(&jobs[i], h);']) {
    assert.equal(findOutsideQueue(`fn f() {\n    ${call}\n}\n`).length, 1, call);
  }
});

test('テストのモジュールの中は見ない', () => {
  const src = `
#[cfg(test)]
mod tests {
    fn t() {
        std::fs::write(&p, "x").unwrap();
    }
}
fn after() {
    std::fs::remove_file(&p).ok();
}
`;
  const found = findOutsideQueue(src);
  assert.equal(found.length, 1, 'テストの後の呼び出しは見る');
  assert.match(found[0][1], /remove_file/);
});

test('コメントと文字列の中の語は見ない', () => {
  assert.deepEqual(findOutsideQueue('// std::fs::rename(a, b) は列で\nlet s = "std::fs::write(";\n'), []);
});
