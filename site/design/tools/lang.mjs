// 言語の案内（src/layouts/Page.astro）を確かめる: 日本語を読まない人が日本語のページを開いた時だけ、英語版への案内が出る。閉じるか、リンクで
//   言語を選んだら、もう出ない。勝手には飛ばない。2 つのページが、hreflang で互いを指す
// 使い方: node site/design/tools/lang.mjs（先に node site/build.mjs）
import { launch, sleep } from './cdp.mjs';
import { pageUrl } from './url.mjs';

let bad = 0;
const ok = (name, pass, got) => { if (!pass) bad++; console.log(`${pass ? 'ok' : 'NG'}  ${name}  ${JSON.stringify(got)}`); };
const STATE = `(() => { const b = document.querySelector('#langbar'); return { lang: document.documentElement.lang, path: location.pathname, langs: navigator.languages.join(), bar: b ? !b.hidden : null }; })()`;
const browser = await launch();
try {
  const ja = await pageUrl('site');
  const en = await pageUrl('en');
  const p = await browser.page();
  await p.size(1440, 900);
  const as = (l) => p.cmd('Emulation.setUserAgentOverride', { userAgent: 'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Safari/537.36', acceptLanguage: l });
  const open = async (l, url) => { await as(l); await p.goto(url, { wait: 400 }); return p.eval(STATE); };
  let s = await open('ja,en-US', ja);
  ok('日本語の人には出ない', s.bar === false && s.path === '/', s);
  s = await open('en-US,ja', ja);
  ok('日本語も読む人には出ない', s.bar === false, s);
  s = await open('en-US,en', ja);
  ok('英語の人に出る。飛ばない', s.bar === true && s.path === '/', s);
  await p.eval(`document.querySelector('#langbar button').click()`);
  s = await open('en-US,en', ja);
  ok('閉じたら、もう出ない', s.bar === false, s);
  await p.eval('localStorage.clear()');
  await open('de-DE', ja);
  await p.eval(`document.querySelector('#langbar a').click()`);
  await sleep(1200);
  s = await p.eval(STATE);
  ok('案内を押すと英語のページ', s.lang === 'en' && s.path === '/en/' && s.bar === null, s);
  await p.eval(`document.querySelector('.ext [data-lang-link]').click()`);
  await sleep(1200);
  s = await p.eval(STATE);
  ok('「日本語」を選ぶと、案内は出ない', s.lang === 'ja' && s.path === '/' && s.bar === false, s);
  for (const [name, url, own] of [['日本語', ja, 'https://jade-md.app/'], ['英語', en, 'https://jade-md.app/en/']]) {
    await p.goto(url, { wait: 200 });
    const h = await p.eval(`(() => ({ canonical: document.querySelector('link[rel=canonical]').href, alt: [...document.querySelectorAll('link[hreflang]')].map((l) => l.hreflang + ' ' + l.href) }))()`);
    ok(`${name}のページの hreflang`, h.canonical === own && h.alt.join() === 'ja https://jade-md.app/,en https://jade-md.app/en/,x-default https://jade-md.app/en/', h);
  }
  const kana = await p.eval(`document.body.innerText.match(/[ぁ-んァ-ヶ一-龠]+/g)`);
  ok('英語のページに、日本語の字が残っていない（言語の名前のほか）', JSON.stringify(kana) === '["日本語"]', kana);
} finally {
  await browser.close();
}
process.exit(bad ? 1 : 0);
