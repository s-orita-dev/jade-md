// 下絵の中の「実物の画面」。data-live="テーマの名前" の箱に、Jade の動かせる画面（/demo/app）を重ねて読み込む。
// 読み込むのは、箱の幅が 860px 以上（data-live-min で変えられる）で、マウスのある画面のときだけ。狭い画面と、読み終わるまでは、箱の中の画像のまま。
// テーマは、設定の画面と同じ道（prefs.js の setPref）で替える。替え終わってから見せるので、初めの暗い画面は見えない。
// 画面の CSP（default-src 'self'）が、中に直に書いたスクリプトを止めるので、同じ住所のファイル（set-theme.js）を読ませる。
// ?still を付けて開くと読み込まない（撮影のとき、絵のままで比べるため）。
// 開いたまま窓の幅を変えたときは、箱の幅を見直す。狭くなったら絵に戻し、広がったら実物に戻す
// （前は、開いたときに 1 度だけ幅を見ていた。広い幅で開いてから狭めると、狭い画面の組み方の上に、縮んだ実物が重なったまま残った。
//   選ぶページ mockups.html の「375px」のボタンで見つけた。2026-12-08。確かめは tools/liveresize.mjs）。
(function () {
  var still = /[?&]still\b/.test(location.search) || !matchMedia('(pointer: fine)').matches;
  var count = 0;

  // 箱の幅が、実物を出せる幅か
  function wide(box) { return box.clientWidth >= (Number(box.getAttribute('data-live-min')) || 860); }

  // 実物の画面に、テーマを替えるスクリプトを 1 つ足す。同じ住所は 2 度動かないので、番号を付けて毎回別の住所にする
  function inject(box, theme) {
    var frame = box._frame;
    if (!frame || !frame._ready) return;
    var s = frame.contentDocument.createElement('script');
    s.type = 'module';
    // 一覧の幅（data-live-side）。data-live-side-media があれば、その条件に合う画面のときだけ広げる
    // （合わない画面では、箱の幅で組み直すので、広げると本文が狭くなりすぎる。アプリの既定の幅のままにする）
    var side = box.getAttribute('data-live-side');
    var sideMedia = box.getAttribute('data-live-side-media');
    var sideQ = side && (!sideMedia || matchMedia(sideMedia).matches) ? '&side=' + encodeURIComponent(side) : '';
    s.src = '/design/set-theme.js?theme=' + encodeURIComponent(theme) + sideQ + '&n=' + (++count);
    // 替え終わったら見せる。その間に箱が狭くなっていたら、見せずに覚えておく（広がったときに sync が見せる）
    s.addEventListener('load', function () { setTimeout(function () { if (wide(box)) box.classList.add('is-live'); else box._narrowed = true; }, 400); });
    s.addEventListener('error', function () { console.warn('set-theme.js を読めない'); });
    frame.contentDocument.head.appendChild(s);
  }

  function setup(box) {
    if (box._frame || !wide(box)) return;
    var theme = box.getAttribute('data-live');
    var frame = document.createElement('iframe');
    frame.title = 'Jade の画面。ここで操作できます';
    frame.src = '/demo/app/index.html?theme=' + (/^(light|jade|ledger)$/.test(theme) ? 'light' : 'dark');
    frame.addEventListener('load', function () {
      // 画面の初めの組み立てが済んでから、テーマを替える
      setTimeout(function () {
        frame._ready = true;
        try { inject(box, box.getAttribute('data-live')); } catch (e) { console.warn('実物の画面のテーマを替えられない:', e); } // 失敗したら、絵のまま
      }, 900);
    });
    box._frame = frame;
    box.appendChild(frame);
  }

  // 下絵のスクリプトから呼ぶ: 箱のテーマを替える。実物を読み込んでいれば、実物も替える
  window.setLiveTheme = function (box, theme) {
    box.setAttribute('data-live', theme);
    try { inject(box, theme); } catch (e) { console.warn('実物の画面のテーマを替えられない:', e); }
  };

  // 窓の幅が変わったときの見直し。is-live を外すのは、狭くなって live.js 自身が外すときだけ覚えておき（_narrowed）、
  // 広がったら、その箱だけ戻す。下絵のスクリプトが自分で外した所（読み直しの間、動かせなかったとき）は、戻さない
  function sync(box) {
    if (!wide(box)) {
      if (box.classList.contains('is-live')) { box._narrowed = true; box.classList.remove('is-live'); }
      return;
    }
    if (!box._frame) { setup(box); return; } // 初めに狭くて読み込まなかった箱は、広がったときに読み込む
    if (box._narrowed) { box._narrowed = false; box.classList.add('is-live'); }
  }

  if (still) return;
  var boxes = document.querySelectorAll('[data-live]');
  for (var i = 0; i < boxes.length; i++) setup(boxes[i]);
  addEventListener('resize', function () { for (var i = 0; i < boxes.length; i++) sync(boxes[i]); });
})();
