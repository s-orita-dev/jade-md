// テーマの色の組（字と地）の WCAG のコントラスト比を出す。見た目の点検（docs/ui-checklist.md の C1・C2・C3）の下調べ用。
//   node tools/ui-contrast.mjs            全テーマ（強調の色の表も含む）の組を TSV で出す
//   node tools/ui-contrast.mjs --fail     4.5 未満（補足の字は 3.0 未満）の組だけを出す
// 値は apps/jade-gpui/src/themes_gen.rs（tools/gen-themes.mjs が作る）から読む。半透明の色は、組の地に重ねてから比べる。
// 画面に描いた色ではなく、テーマの値の比なので、字の太さ・大きさ・すりガラスの透けは入らない（それは画像で見る）。
// すりガラスの表（GLASS_THEMES・ACCENT_GLASS_THEMES）の半透明の地は、透けた先を入れずに比べるので目安にとどめる。
import { readFileSync } from 'node:fs';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';

const src = readFileSync(join(dirname(fileURLToPath(import.meta.url)), '..', 'apps', 'jade-gpui', 'src', 'themes_gen.rs'), 'utf8');

// `key: "…"` から次の `key: "` までを 1 つのテーマとし、その中の `c: Colors { … }` の値を読む
function themes() {
    const out = [];
    const re = /key: "([^"]+)",[\s\S]*?\bc: Colors \{([\s\S]*?)\}/g;
    let m;
    while ((m = re.exec(src))) {
        const c = {};
        for (const f of m[2].matchAll(/(\w+): 0x([0-9a-fA-F]{8})/g)) c[f[1]] = parseInt(f[2], 16) >>> 0;
        // 表の名前（THEMES・ACCENT_THEMES など）を、手前の `static`・`const` の名前から取る
        const head = src.lastIndexOf('pub const ', m.index);
        const table = head >= 0 ? (src.slice(head).match(/pub const (\w+)/) || [])[1] : '';
        out.push({ table, key: m[1], c });
    }
    return out;
}

const rgba = (v) => ({ r: (v >>> 24) & 255, g: (v >>> 16) & 255, b: (v >>> 8) & 255, a: (v & 255) / 255 });
const over = (fg, bg) => ({
    r: fg.r * fg.a + bg.r * (1 - fg.a),
    g: fg.g * fg.a + bg.g * (1 - fg.a),
    b: fg.b * fg.a + bg.b * (1 - fg.a),
    a: 1,
});
const lin = (x) => {
    const s = x / 255;
    return s <= 0.03928 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
};
const lum = (c) => 0.2126 * lin(c.r) + 0.7152 * lin(c.g) + 0.0722 * lin(c.b);
function ratio(fgV, bgV, baseV) {
    // 地が半透明なら、その下の地（base）に重ねる
    const bg = baseV === undefined ? rgba(bgV) : over(rgba(bgV), rgba(baseV));
    const fg = over(rgba(fgV), bg);
    const [a, b] = [lum(fg), lum(bg)].sort((x, y) => y - x);
    return (a + 0.05) / (b + 0.05);
}

// 字・地・（地の下の地）・必要な比・何の字か
const PAIRS = [
    ['text', 'bg', null, 4.5, '本文'],
    ['sub', 'bg', null, 4.5, '補足（日付・説明）'],
    ['sub', 'bar_bg', null, 4.5, 'タブの帯・情報パネルの補足'],
    ['sub', 'input_bg', null, 4.5, '入力欄の案内'],
    ['accent', 'bg', null, 4.5, '強調の色の字（ホームの「新規メモ」など）'],
    ['on_accent', 'accent', null, 4.5, '強調の色のボタンの字'],
    ['side_text', 'side_bg', null, 4.5, 'サイドバーの字'],
    ['side_sub', 'side_bg', null, 4.5, 'サイドバーの補足（件数・見出し）'],
    ['side_sel_text', 'side_sel_bg', 'side_bg', 4.5, '選んだ行の字'],
    ['side_sub', 'side_sel_bg', 'side_bg', 3.0, '選んだ行の上の補足（件数）'],
    ['side_text', 'side_hover', 'side_bg', 4.5, '乗せた行の字'],
    ['side_accent', 'side_bg', null, 3.0, 'サイドバーの強調の印'],
    ['toast_text', 'toast_bg', null, 4.5, 'お知らせ'],
    ['text', 'selection', 'bg', 4.5, '選んだ字（本文）'],
    ['mark_text', 'mark_bg', 'bg', 4.5, '検索の一致'],
    ['code_inline_text', 'code_inline_bg', 'bg', 4.5, 'インラインコード'],
];

const failOnly = process.argv.includes('--fail');
console.log(['表', 'テーマ', '字', '地', '比', '要る比', '何の字か'].join('\t'));
for (const t of themes()) {
    for (const [fg, bg, base, need, what] of PAIRS) {
        if (t.c[fg] === undefined || t.c[bg] === undefined) continue;
        const r = ratio(t.c[fg], t.c[bg], base ? t.c[base] : undefined);
        if (failOnly && r >= need) continue;
        console.log([t.table, t.key, fg, bg, r.toFixed(2), need, what].join('\t'));
    }
}
