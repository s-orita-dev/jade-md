// 同じ本文・同じ選択から、同じ操作の並びを両側に流し、操作ごとに状態を比べる（docs/cm-parity.md）。
//   比べるもの:
//     ・本文と選択（すべての範囲の始めと終わり）。初めて食い違ったら、そこで止める（その後は比べても意味が無い）
//     ・見えている位置: 主の選択の head が画面に見えているか、画面のいちばん上の行。行の高さ・字の幅が両側で少し違うので、
//       いちばん上の行は、見えている行の数の 1 割（2 行以上）までの差を同じとみなす。食い違っても止めず、最初の 1 つを残す
import { DOCS, describeOp } from './vocab.mjs';
import { posOf } from './sides.mjs';

export const norm = (t) => t.replace(/\r\n?/g, '\n');

const selKey = (sels) => sels.map(([a, h]) => `${a}>${h}`).join(',');
// 主の選択は同じ位置で、残りは順を問わず比べる
const sameSels = (a, b) => a.length === b.length && selKey(a.slice(0, 1)) === selKey(b.slice(0, 1)) && selKey(a.slice(1).sort()) === selKey(b.slice(1).sort());

export function stateDiff(cm, rs) {
  if (cm.text !== rs.text) return 'text';
  if (cm.dirty !== rs.dirty) return 'dirty';
  if (!sameSels(cm.sels, rs.sels)) return 'selection';
  return null;
}

export function viewDiff(cm, rs, visibleLines) {
  if (cm.caretVisible !== rs.caretVisible) return 'caret';
  const tol = Math.max(2, Math.round(visibleLines * 0.1));
  if (Math.abs(cm.topLine - rs.topLine) > tol) return 'scroll';
  return null;
}

// 両側の状態の要点（出力用。本文は長ければ詰める）
export function brief(s) {
  const t = s.text.length > 160 ? `${s.text.slice(0, 80)}…${s.text.slice(-60)}` : s.text;
  return { text: t, sels: s.sels, topLine: s.topLine, caretVisible: s.caretVisible, headLine: s.headLine };
}

// 1 つの並びを流す。{ doc, start: [anchor, head] | null, ops } → { stateAt, view, skipped, steps }
//   stateAt: 本文・選択が初めて食い違った操作 { i（0 は最初の本文を入れた所）, op, before, cm, rs, kind } か null
export async function play(both, run, { visibleLines = 25 } = {}) {
  const { cm, rs } = both;
  // 本文は CRLF のまま入れる（読み込みでの改行の扱いも比べる）。位置は、改行をそろえた本文で数える
  await Promise.all([cm.load(DOCS[run.doc]), rs.load(DOCS[run.doc])]);
  if (run.start) await Promise.all([cm.select(...run.start), rs.select(...run.start)]);
  let [a, b] = await Promise.all([cm.snap(), rs.snap()]);
  const out = { stateAt: null, view: null, skipped: 0, steps: 0 };
  let kind = stateDiff(a, b);
  if (kind) {
    out.stateAt = { i: 0, op: '最初の本文と選択', before: null, cm: brief(a), rs: brief(b), kind };
    return out;
  }
  for (let i = 0; i < run.ops.length; i++) {
    const o = run.ops[i];
    const before = a;
    // 位置を割合で持つ操作は、同じ本文から同じ位置を決める（ここまで本文は同じ）
    const r = await Promise.all([cm.apply(o, before), rs.apply(o, before)]);
    if (r.includes('skip')) {
      // 片方でも押せない（見えていない）なら、その操作は無かったことにはできないので、ここで終わる
      out.skipped = 1;
      break;
    }
    out.steps = i + 1;
    [a, b] = await Promise.all([cm.snap(), rs.snap()]);
    kind = stateDiff(a, b);
    if (kind) {
      out.stateAt = { i: i + 1, op: describeOp(o), before: brief(before), cm: brief(a), rs: brief(b), kind };
      return out;
    }
    const v = viewDiff(a, b, visibleLines);
    if (v && !out.view) out.view = { i: i + 1, op: describeOp(o), before: brief(before), cm: brief(a), rs: brief(b), kind: v };
  }
  return out;
}

export { posOf };
