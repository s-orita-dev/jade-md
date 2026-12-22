// i18n-check.mjs（画面の文の訳の見落としを止める）を、わざと壊した例で確かめる
import test from 'node:test';
import assert from 'node:assert/strict';
import { mkdtempSync, mkdirSync, writeFileSync, rmSync } from 'node:fs';
import { join } from 'node:path';
import { tmpdir } from 'node:os';
import { check, checkTable, checkTf, enPlaceholders, japaneseLiterals, lexRust, unescapeRust, escTsv, unescTsv } from './i18n-check.mjs';

test('コメント・テスト・バイト列の中の日本語は数えない', () => {
  const src = [
    '// 日本語のコメント',
    '/* 囲みの /* 入れ子の */ コメント */',
    'fn a() -> &str { "見える文" }',
    'fn b() { let c = \'あ\'; let l: &\'static str = r#"生の"文"#; let b = b"x"; }',
    '#[cfg(test)]',
    'mod tests { fn t() { let s = "テストの文"; } }',
    '#[test]',
    'fn u() { let s = "テストの関数"; }',
  ].join('\n');
  const got = japaneseLiterals(src).map((l) => l.value);
  assert.deepEqual(got, ['見える文', '生の"文']);
});

// 2026-12-12: かな・漢字の無い、全角のかっこ・記号だけの文（「Markdown（.md）」・「{label}（{e}）」）を日本語の文と数えず、
//   書き出しの下の段に「（.md）」が英語の画面でも残った（段 A の英語の E2E で見つけた）
test('全角のかっこ・記号だけの文も、日本語の文と数える', () => {
  const src = ['fn a() { m("Markdown（.md）"); f(format!("{label}（{e}）")); g("「{}」"); h("　"); }', 'fn b() { x("ascii (ok)"); y("…"); }'].join('\n');
  const got = japaneseLiterals(src).map((l) => l.value);
  assert.deepEqual(got, ['Markdown（.md）', '{label}（{e}）', '「{}」', '　']);
});

test('tr・n_・tf! を通った文と、通っていない文を見分ける', () => {
  const src = 'fn a() { tr("訳す"); crate::i18n::n_("印"); tf!("{n} 件", n = n); foo("訳さない"); xtr("名前が違う"); }';
  const got = Object.fromEntries(japaneseLiterals(src).map((l) => [l.value, l.wrap]));
  assert.deepEqual(got, { 訳す: 'tr', 印: 'n_', '{n} 件': 'tf', 訳さない: null, 名前が違う: null });
});

// 同じ日本語で英語が分かれる所（見出しの「リンク」は Links・操作の「リンク」は Link）は、trc! で文脈を付けて鍵を分ける。
//   鍵は「日本語 + \u0001 + 文脈」で、表では「リンク\c情報パネルの見出し」と書く。文脈の文は画面に出ないので、数えない
test('trc! の文は、文脈の付いた鍵として数え、文脈の文は数えない', () => {
  const src = 'fn f() { a(trc!("リンク", "情報パネルの見出し")); b(tr("リンク")); }';
  const got = japaneseLiterals(src).map((l) => [l.value, l.wrap]);
  assert.deepEqual(got, [['リンク\u0001情報パネルの見出し', 'trc'], ['リンク', 'tr']]);
  assert.equal(escTsv('リンク\u0001情報パネルの見出し'), 'リンク\\c情報パネルの見出し');
  assert.equal(unescTsv('リンク\\c情報パネルの見出し'), 'リンク\u0001情報パネルの見出し');
  // 文脈の付いた鍵が表に無ければ止める（文脈の無い「リンク」の行があっても、代わりにしない）
  const wrapped = japaneseLiterals(src).map((l) => ({ ...l, file: 'f.rs' }));
  const p = checkTable('t.tsv', '日本語\t英語\nリンク\tLink\n', wrapped);
  assert.ok(p.some((x) => /リンク\u0001情報パネルの見出し.*無い/.test(x)), p.join(' / '));
  assert.deepEqual(checkTable('t.tsv', '日本語\t英語\nリンク\tLink\nリンク\\c情報パネルの見出し\tLinks\n', wrapped), []);
});

test('expect・assert・属性の文は、決まりで訳さない', () => {
  const src = 'fn a() { x.expect("固定の正規表現"); assert!(ok, "壊れた"); }\n#[expect(clippy::x, reason = "理由")]\nfn b() {}';
  for (const l of japaneseLiterals(src)) assert.ok(l.kept, l.value);
});

test('Rust のエスケープと、表のエスケープ', () => {
  assert.equal(unescapeRust('a\\nb\\t\\"\\u{3042}\\\n    c'), 'a\nb\t"あc');
  for (const s of ['テーマ: ', ' 頭', '改行\nあり', 'タブ\tと\\']) assert.equal(unescTsv(escTsv(s)), s);
  assert.equal(escTsv('テーマ: '), 'テーマ:\\s');
  assert.equal(lexRust('"a" // "b"').literals.length, 1);
});

test('tf! は {名前} だけを使い、名前を全部「名前 = 値」で渡す', () => {
  const lit = (value, args) => ({ file: 'f.rs', line: 1, value, wrap: 'tf', args });
  assert.deepEqual(checkTf(lit('「{name}」を削除', ['name'])), []);
  // 暗黙の取り込み（format! と同じに書いて、値を渡し忘れた）
  assert.equal(checkTf(lit('「{name}」を削除', [])).length, 1);
  // 書式の指定・位置の {}
  assert.equal(checkTf(lit('{ratio:.1}:1', ['ratio'])).length, 1);
  assert.equal(checkTf(lit('{} 件', [])).length, 1);
  // 渡したが使っていない
  assert.equal(checkTf(lit('件', ['n'])).length, 1);
});

test('英語の表の {名前} と数の形', () => {
  assert.deepEqual(enPlaceholders('{n} {n|note|notes} in {folder}').names, ['n', 'n', 'folder']);
  assert.equal(enPlaceholders('{n|note}').errors.length, 1);
  assert.equal(enPlaceholders('{a b}').errors.length, 1);
  assert.equal(enPlaceholders('only }').errors.length, 1);
  assert.deepEqual(enPlaceholders('{{literal}}').names, []);
});

test('英語の表の崩れを 1 つずつ止める', () => {
  const wrapped = [
    { file: 'f.rs', line: 1, value: 'メモ', wrap: 'tr' },
    { file: 'f.rs', line: 2, value: '{n} 件', wrap: 'tf' },
    { file: 'f.rs', line: 3, value: 'テーマ: ', wrap: 'n_' },
  ];
  const ok = '日本語\t英語\n{n} 件\t{n} {n|item|items}\nテーマ:\\s\tTheme:\\s\nメモ\tNote\n';
  assert.deepEqual(checkTable('t.tsv', ok, wrapped), []);
  const bad = (text, re) => {
    const p = checkTable('t.tsv', text, wrapped);
    assert.ok(p.some((x) => re.test(x)), `${re} が出ない: ${p.join(' / ')}`);
  };
  // 訳が空
  bad('日本語\t英語\n{n} 件\t{n} items\nテーマ:\\s\tTheme:\\s\nメモ\t\n', /訳が空/);
  // かな・漢字・全角の記号が残る
  bad('日本語\t英語\n{n} 件\t{n} 件\nテーマ:\\s\tTheme:\\s\nメモ\tNote\n', /かな・漢字/);
  bad('日本語\t英語\n{n} 件\t{n} items\nテーマ:\\s\tTheme:\\s\nメモ\t（Note）\n', /かな・漢字/);
  // {名前} がそろわない
  bad('日本語\t英語\n{n} 件\t{count} items\nテーマ:\\s\tTheme:\\s\nメモ\tNote\n', /そろわない/);
  // tr の文に {名前}
  bad('日本語\t英語\n{n} 件\t{n} items\nテーマ:\\s\tTheme:\\s\nメモ\t{x}\n', /値を埋められない/);
  // 終わりの空白を落とした
  bad('日本語\t英語\n{n} 件\t{n} items\nテーマ:\\s\tTheme:\nメモ\tNote\n', /空白/);
  // 鍵がソースに無い・ソースの文が表に無い
  bad('日本語\t英語\n{n} 件\t{n} items\nテーマ:\\s\tTheme:\\s\nメモ\tNote\n無い鍵\tGone\n', /通っていない/);
  bad('日本語\t英語\n{n} 件\t{n} items\nテーマ:\\s\tTheme:\\s\n', /英語が t\.tsv に無い/);
  // 順・見出し・列
  bad('日本語\t英語\nメモ\tNote\n{n} 件\t{n} items\nテーマ:\\s\tTheme:\\s\n', /鍵の順/);
  bad('ja\ten\n{n} 件\t{n} items\nテーマ:\\s\tTheme:\\s\nメモ\tNote\n', /見出し/);
  // 対訳の決まり（docs/i18n-glossary.md）: 引用符は “ ”、数と px の間は空白
  bad('日本語\t英語\n{n} 件\t{n} items\nテーマ:\\s\tTheme:\\s\nメモ\t"Note"\n', /引用符/);
  // 鍵にもまっすぐの " がある行（名前に使えない字の一覧）は、字そのものなので通す
  const quote = [{ file: 'f.rs', line: 1, value: '" は使えません', wrap: 'tr' }];
  assert.deepEqual(checkTable('t.tsv', '日本語\t英語\n" は使えません\t" isn’t allowed.\n', quote), []);
  bad('日本語\t英語\n{n} 件\t{n}px\nテーマ:\\s\tTheme:\\s\nメモ\tNote\n', /px/);
  bad('日本語\t英語\n{n} 件\t{n} items\textra\nテーマ:\\s\tTheme:\\s\nメモ\tNote\n', /2 列/);
  // 数の形の書き忘れ（日本語は「{n} 件」と数を数えるのに、英語が {n|…|…} の無い「{n} items」。1 のとき「1 items」になる）
  bad('日本語\t英語\n{n} 件\t{n} items\nテーマ:\\s\tTheme:\\s\nメモ\tNote\n', /数の形/);
});

// 小さなリポジトリを作って、全体の check を回す
function repo(files) {
  const dir = mkdtempSync(join(tmpdir(), 'jade-i18n-check-'));
  for (const [p, text] of Object.entries(files)) {
    mkdirSync(join(dir, p, '..'), { recursive: true });
    writeFileSync(join(dir, p), text);
  }
  return dir;
}
const LISTS = {
  'tools/i18n/keep-ja.tsv': '道\t文\t訳さない理由\napps/jade-gpui/src/a.rs\t日本語\t固有の名前: 言語の名前\n',
  'tools/i18n/todo-ja.tsv': '道\t文\napps/jade-gpui/src/a.rs\tまだ\n',
};

test('全体: 訳した・訳さない・まだの 3 つに入っていれば通る', () => {
  const dir = repo({
    ...LISTS,
    'apps/jade-gpui/src/a.rs': 'fn a() { tr("設定"); "日本語"; "まだ"; }\n',
    'apps/jade-gpui/i18n/en/a.tsv': '日本語\t英語\n設定\tSettings\n',
  });
  try {
    assert.deepEqual(check(dir, { base: null }).problems, []);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

test('全体: 新しい日本語の文（どれにも入らない）を止める', () => {
  const dir = repo({ ...LISTS, 'apps/jade-gpui/src/a.rs': 'fn a() { "日本語"; "まだ"; "新しい文"; }\n' });
  try {
    const p = check(dir, { base: null }).problems;
    assert.equal(p.length, 1);
    assert.match(p[0], /新しい文/);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

test('全体: まだ訳していない物の一覧は増やせない（枝の分かれ目より増えたら止める）', () => {
  const dir = repo({
    'tools/i18n/keep-ja.tsv': LISTS['tools/i18n/keep-ja.tsv'],
    'tools/i18n/todo-ja.tsv': '道\t文\napps/jade-gpui/src/a.rs\tまだ\napps/jade-gpui/src/a.rs\t足した\n',
    'apps/jade-gpui/src/a.rs': 'fn a() { "日本語"; "まだ"; "足した"; }\n',
  });
  try {
    const p = check(dir, { base: ['apps/jade-gpui/src/a.rs\tまだ'] }).problems;
    assert.equal(p.length, 1);
    assert.match(p[0], /足した/);
    assert.match(p[0], /増やせない/);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

test('全体: 訳した文が一覧に残っていたら、消すように言う', () => {
  const dir = repo({
    ...LISTS,
    'apps/jade-gpui/src/a.rs': 'fn a() { "日本語"; tr("まだ"); }\n',
    'apps/jade-gpui/i18n/en/a.tsv': '日本語\t英語\nまだ\tNot yet\n',
  });
  try {
    const p = check(dir, { base: null }).problems;
    assert.equal(p.length, 1);
    assert.match(p[0], /--update/);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

test('全体: 同じ鍵の訳が、2 つの表で違えば止める', () => {
  const dir = repo({
    ...LISTS,
    'apps/jade-gpui/src/a.rs': 'fn a() { "日本語"; "まだ"; tr("保存"); }\n',
    'apps/jade-gpui/src/b.rs': 'fn b() { tr("保存"); }\n',
    'apps/jade-gpui/i18n/en/a.tsv': '日本語\t英語\n保存\tSave\n',
    'apps/jade-gpui/i18n/en/b.tsv': '日本語\t英語\n保存\tStore\n',
  });
  try {
    const p = check(dir, { base: null }).problems;
    assert.equal(p.length, 1);
    assert.match(p[0], /違う/);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

test('全体: 訳さない理由は、決まった種類から選ぶ（「なんとなく」では通らない）', () => {
  const dir = repo({
    ...LISTS,
    'tools/i18n/keep-ja.tsv': '道\t文\t訳さない理由\napps/jade-gpui/src/a.rs\t日本語\tなんとなく\n',
    'apps/jade-gpui/src/a.rs': 'fn a() { "日本語"; "まだ"; }\n',
  });
  try {
    const p = check(dir, { base: null }).problems;
    assert.equal(p.length, 1);
    assert.match(p[0], /種類/);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

test('全体: 枝の分かれ目の一覧を読めず、減る方かを見られないときは、黙らずに 1 行知らせる', () => {
  const dir = repo({ ...LISTS, 'apps/jade-gpui/src/a.rs': 'fn a() { "日本語"; "まだ"; }\n' });
  try {
    const r = check(dir, { base: null });
    assert.deepEqual(r.problems, []);
    assert.equal(r.notes?.length, 1);
    assert.match(r.notes[0], /減る方/);
    assert.deepEqual(check(dir, { base: ['apps/jade-gpui/src/a.rs\tまだ'] }).notes, []);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});
