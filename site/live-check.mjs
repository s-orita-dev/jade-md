// 公開した後に、本番（https://jade-md.app）の中身が site/dist と同じかを、全部のファイルで確かめる。無いファイルに 404 を返すかも見る。
// 公開の直後は行き渡っていないので、2 分まで、違うファイルだけを読み直す。1 つでも違えば、終了コード 1。
// サイトの IP アドレスの全部で見る。Cloudflare のキャッシュは拠点ごとに別で、アドレスによって違う拠点につながる（2026-12-22、東京の拠点だけが
// 違う中身を持っていて、香港の拠点につながった fetch は、同じだと答えた）。
// 使い方: node site/live-check.mjs（npx wrangler pages deploy のすぐ後に動かす。ページをブラウザーで開くのは、これが通ってから）
import dns from 'node:dns/promises';
import fs from 'node:fs';
import https from 'node:https';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const SITE = 'https://jade-md.app/';
const dist = path.join(path.dirname(fileURLToPath(import.meta.url)), 'dist');
const files = fs.readdirSync(dist, { recursive: true, withFileTypes: true }).filter((e) => e.isFile())
  .map((e) => path.relative(dist, path.join(e.parentPath, e.name)).replaceAll('\\', '/'))
  .filter((f) => f !== '_headers' && !f.split('/').some((s) => s.startsWith('.')));
// Pages は、/x/index.html を /x/ へ、/x.html を /x へ送り直すので、送り先を読む
const ips = await dns.resolve4(new URL(SITE).hostname);
const agents = new Map(ips.map((ip) => [ip, new https.Agent({ keepAlive: true, maxSockets: 16, lookup: (_h, o, cb) => (o.all ? cb(null, [{ address: ip, family: 4 }]) : cb(null, ip, 4)) })]));
const pops = new Set();
const get = (url, ip, hops = 3) => new Promise((resolve, reject) => {
  https.get(url, { agent: agents.get(ip) }, (r) => {
    pops.add(String(r.headers['cf-ray']).split('-')[1]);
    if (r.statusCode >= 300 && r.statusCode < 400 && r.headers.location && hops) {
      r.resume();
      return resolve(get(new URL(r.headers.location, url), ip, hops - 1));
    }
    const parts = [];
    r.on('data', (d) => parts.push(d)).on('error', reject).on('end', () => resolve({ status: r.statusCode, type: r.headers['content-type'] ?? '', body: Buffer.concat(parts) }));
  }).setTimeout(20000, function () { this.destroy(new Error('20 秒返事が無い')); }).on('error', reject);
});
const check = async (f, ip) => {
  try {
    const { status, type, body } = await get(new URL(f.split('/').map(encodeURIComponent).join('/'), SITE), ip);
    if (status !== 200 && f !== '404.html') return `${status}`;
    if (/\.(css|js|mjs)$/.test(f) && !/css|javascript/.test(type)) return `種類が ${type}`;
    // Cloudflare のアクセス解析が HTML の終わりに足すタグは、比べる前に除く
    const got = f.endsWith('.html') ? Buffer.from(body.toString().replace(/<script[^>]+static\.cloudflareinsights\.com[^>]*><\/script>\n?/, '')) : body;
    return got.equals(fs.readFileSync(path.join(dist, f))) ? '' : `中身が違う（${body.length} バイト、${type}）`;
  } catch (e) {
    return `読めない: ${e.message}`;
  }
};
let left = ips.flatMap((ip) => files.map((f) => [f, ip]));
const until = Date.now() + 120000;
for (;;) {
  const bad = [];
  const queue = left.slice();
  await Promise.all(Array.from({ length: 16 }, async () => {
    for (let x; (x = queue.pop());) {
      const why = await check(x[0], x[1]);
      if (why) bad.push([x[0], x[1], why]);
    }
  }));
  left = bad;
  if (!left.length || Date.now() > until) break;
  console.log(`まだ違う物が ${left.length} 個。10 秒後に読み直す`);
  await new Promise((r) => setTimeout(r, 10000));
}
for (const [f, ip, why] of left) console.log(`NG  ${f}（${ip}）  ${why}`);
const none = (await get(new URL(`assets/no-such-file-${Date.now()}.css`, SITE), ips[0])).status;
if (none !== 404) console.log(`NG  無いファイルに ${none} を返す（404 のはず）`);
if (left.length || none !== 404) process.exit(1);
for (const a of agents.values()) a.destroy();
console.log(`本番の ${files.length} ファイルが、${ips.join('・')}（拠点 ${[...pops].join('・')}）で、site/dist と同じです。無いファイルには 404 を返します`);
