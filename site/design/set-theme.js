// 実物の画面（/demo/app）の中で読む。住所の ?theme= のテーマに替える。&side= があれば、一覧の幅も替える。
// 画面が読んでいるのと同じ prefs.js を読むので、設定の画面で替えたのと同じ道を通る。下絵のための裏口で、公開する物には入らない。
import { setPref } from '/demo/app/prefs.js';

const theme = new URL(import.meta.url).searchParams.get('theme');
if (/^(light|dark|jade|jade-deep|solarized-osaka|solarized-okinawa|ledger)$/.test(theme || '')) setPref('theme', theme);
else console.warn('知らないテーマ:', theme);

// 一覧の幅。アプリが仕切りを引いたときに書くのと同じ変数（list.js の setSideWidth）。3 桁の数だけを通す
const side = new URL(import.meta.url).searchParams.get('side');
if (/^[0-9]{3}$/.test(side || '')) document.documentElement.style.setProperty('--side-w', side + 'px');
