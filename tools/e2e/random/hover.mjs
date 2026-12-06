// 無作為の操作の「リンクに乗せる」手（editor.mjs の hover の操作と、app.mjs の Soak.maybeHover が使う）。
//   2.6.0 で、自分のメモへのリンクに Ctrl を押して乗せると落ちた（R197）。無作為の操作にマウスを乗せる手が無く、
//   見本のリンクがどれも別のメモを指していたので、踏まなかった。

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

/** 本文 text のリンク（[[…]]）の開始位置の一覧 */
export function linkStarts(text) {
  return [...text.matchAll(/\[\[[^\]\n]+\]\]/g)].map((m) => ({ index: m.index, text: m[0] }));
}

/**
 * 本文 text のリンクの 1 つ（at: 0〜1 の割合で選ぶ）に、マウスを乗せる。ctrl なら Ctrl を押して（すぐ出る）、
 * そうでなければ、小窓が出るまでの 0.5 秒より長く待つ。小窓を出した後は、1 行目の上へマウスを離す（小窓が後の操作の
 * 押す所を覆わないように）。乗せたリンク（{ index, text }）を返す。リンクが無い・描いていなければ何もせず null。
 * onPick は、乗せる前に、選んだリンクで呼ぶ（無作為の操作の記録に、落ちる前に残すため）。
 * 約束（落ちない・フォーカスが外れない）は、呼んだ側が見る
 */
export async function hoverLink(app, text, { at, ctrl, onPick = () => {} }) {
  const links = linkStarts(text);
  if (!links.length) return null;
  const link = links[Math.min(links.length - 1, Math.floor(at * links.length))];
  // リンクの中の 1 字目（[[ の後ろ）。名前が 1 字でも、閉じかっこに当てない（+3 だと閉じかっこの上になり、リンクから外れる）
  const p = await app.charCenter(link.index + 2);
  if (!p) return null;
  onPick(link);
  await app.hover(p.x, p.y, { mods: ctrl ? 'Ctrl' : '' });
  if (!ctrl) await sleep(600);
  for (let i = 0; i < 2; i++) await app.send('frame');
  const away = await app.charCenter(0);
  if (away) await app.hover(away.x, Math.max(1, away.y - 30));
  await sleep(300);
  await app.send('frame');
  return link;
}
