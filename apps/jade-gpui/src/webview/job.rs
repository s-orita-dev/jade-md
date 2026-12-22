//! 描く依頼の型・待ち行列・結果の表（GPUI にも WebView2 にも依存しない部分）。
//!
//! 編集欄は `Book::lookup` で結果を頼む。結果があれば返し、無ければ待ち行列に積む。
//! 描く側（別のスレッド）は `next_job` で仕事を 1 つ受け取り、終わったら `finish` で結果を返す。

use crate::i18n::{tf, tr};
use std::collections::HashMap;
use std::sync::Arc;

/// 描くものの種類
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Kind {
    Mermaid,
    /// 数式（KaTeX）。`display` は行の数式（`$$…$$`）か。false なら文中の `$…$`
    Math {
        display: bool,
    },
    /// 本文の HTML ブロック。無害化して WebView2 に置き、撮った画像にする（SVG は無い）。
    /// 画像・開け閉めの状態・折り返す幅が変わると、別の結果になる
    Html {
        /// 折り返す幅（CSS px。`html_width` で 32 の倍数にしたもの）
        width: u32,
        /// 開け閉めを書いたときと逆にする `<details>` の印（文書の中の順の番号を、下の位から 1 つずつ。32 個まで）
        flips: u32,
        /// 画像（`images/…`）を読むメモのフォルダ（実際の場所。分からなければ空）
        dir: Arc<str>,
    },
}

/// HTML ブロックを折り返す幅（CSS px）を決める。入れ物の幅を 32 の倍数に切り下げる。
/// 窓の幅を少し変えるたびに撮り直さないため。狭すぎる・WebView2 の窓（1600）より広い幅は収める
pub fn html_width(avail: f32) -> u32 {
    let w = if avail.is_finite() { avail } else { 0. };
    ((w / 32.).floor() as u32).clamp(5, 50) * 32
}

/// 描き方を変える見た目（テーマの明暗と文字色）。キーに入るので、テーマを変えると別の結果になる
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Look {
    pub dark: bool,
    /// 文字色（0xRRGGBB）
    pub fg: u32,
}

/// 描く依頼のキー。同じキーは描き直さない
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Source {
    pub kind: Kind,
    pub text: Arc<str>,
    pub look: Look,
}

impl Source {
    /// 図の配色は明暗だけで決まる（Electron 版も明るい・暗いの 2 通り）ので、文字色は見ない。
    /// 文字色まで鍵に入れると、明暗が同じテーマへの切り替えで、同じ図を描き直してしまう。
    /// 式は逆に、文字色で描く（明暗は見ない）
    pub fn new(kind: Kind, text: impl Into<Arc<str>>, look: Look) -> Self {
        let look = match kind {
            Kind::Mermaid => Look { fg: 0, ..look },
            Kind::Math { .. } => Look {
                dark: false,
                ..look
            },
            // 文字色と、リンクの色の明暗の両方で描く
            Kind::Html { .. } => look,
        };
        Self {
            kind,
            text: text.into(),
            look,
        }
    }
}

/// 画像の倍率（画面の倍率 × 本文の倍率）。0.25 刻みに切り上げ、1〜4 に収める。
/// f32 は Hash できないので 1/4 単位の整数で持つ
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct Scale(u8);

impl Scale {
    const MIN: u8 = 4;
    const MAX: u8 = 16;

    pub fn from_factor(factor: f32) -> Self {
        // 数でないもの（NaN）は等倍にする。切り上げの前に 1e-3 を引き、1.5000001 のような誤差で 1 段上がらないようにする
        let quarters = if factor.is_finite() {
            ((factor - 1e-3) * 4.)
                .ceil()
                .clamp(Self::MIN as f32, Self::MAX as f32) as u8
        } else {
            Self::MIN
        };
        Self(quarters)
    }

    pub fn as_f32(self) -> f32 {
        self.0 as f32 / 4.
    }
}

/// 描けなかった理由から、見せる 1 行を取り出す（Electron 版は `message.split('\n')[0]`）。
/// 空でない最初の行を取り、先頭の `Error: ` を外す
pub fn error_line(why: &str) -> String {
    let line = why
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or(tr("原因が分かりません"));
    line.strip_prefix("Error: ").unwrap_or(line).to_owned()
}

/// 描けなかった図の下に出す 1 行（Electron 版の「図を描けませんでした: <エラーの 1 行目>」と同じ）
pub fn failure_note(why: &str) -> String {
    tf!("図を描けませんでした: {why}", why = error_line(why))
}

/// 画像の上の、押せる所（画像の左上を原点にした CSS px。HTML ブロックのリンクと `<summary>`）
#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub action: HitAction,
}

#[derive(Clone, Debug, PartialEq)]
pub enum HitAction {
    /// リンク（`<a href>` に書いてあった行き先）
    Link(String),
    /// `<details>` の開け閉め（文書の中の順の番号）
    Toggle(u32),
}

/// 描き終えたもの（画像の型 `I` は呼ぶ側が決める）
pub struct Done<I> {
    /// 図と式だけ（HTML は撮るので無い）。あれば、倍率が変わったとき WebView を呼ばずに描き直せる
    pub svg: Option<Arc<str>>,
    /// 押せる所（HTML だけ）
    pub hits: Arc<[Hit]>,
    /// CSS px
    pub size: (f32, f32),
    /// 上端から文字のベースラインまでの長さ（CSS px。式だけ。図は 0）。文の中の式を、文字の高さにそろえるのに使う
    pub baseline: f32,
    pub image: I,
}

/// ある依頼の、いまの状態
enum State<I> {
    /// 待ち行列にある・描いている
    Pending,
    /// 描けた。倍率ごとの画像を持つ（SVG があるので、倍率が変わっても WebView を呼ばずに描き直せる）
    Ready {
        svg: Option<Arc<str>>,
        size: (f32, f32),
        baseline: f32,
        hits: Arc<[Hit]>,
        images: Vec<(Scale, I)>,
    },
    /// 描けなかった（理由）。文字のまま出す
    Failed(String),
}

/// 依頼の今の状態（Book::known。頼まずに見るだけ）
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Known {
    /// まだ頼んでいない
    Unknown,
    Pending,
    Ready,
    Failed,
}

/// 編集欄が受け取る結果
#[derive(Debug, PartialEq)]
pub enum Seen<I> {
    /// `size` は CSS px。画像は `scale` と違う倍率のことがある（描き直している間は、近い倍率のものを出す）
    Ready {
        image: I,
        size: (f32, f32),
        baseline: f32,
        hits: Arc<[Hit]>,
        /// 頼んだ倍率の画像か。false なら描き直しを待っている（終わったら描き直してもらう）
        exact: bool,
    },
    Pending,
    Failed(String),
}

struct Entry<I> {
    state: State<I>,
    /// 最後に見た（lookup した）順。古いものから捨てる
    used: u64,
}

/// 依頼 → 結果。上限を超えたら、最も長く見ていないものから捨てる（待っているものは捨てない）
struct Store<I> {
    map: HashMap<Source, Entry<I>>,
    tick: u64,
    cap: usize,
}

impl<I> Store<I> {
    fn new(cap: usize) -> Self {
        Self {
            map: HashMap::new(),
            tick: 0,
            cap,
        }
    }

    fn touch(&mut self, source: &Source) -> Option<&mut State<I>> {
        self.tick += 1;
        let tick = self.tick;
        self.map.get_mut(source).map(|e| {
            e.used = tick;
            &mut e.state
        })
    }

    fn put(&mut self, source: Source, state: State<I>) {
        self.tick += 1;
        let used = self.tick;
        self.map.insert(source.clone(), Entry { state, used });
        while self.map.len() > self.cap {
            let oldest = self
                .map
                .iter()
                // 入れたばかりのものは捨てない
                .filter(|(k, e)| **k != source && !matches!(e.state, State::Pending))
                .min_by_key(|(_, e)| e.used)
                .map(|(k, _)| k.clone());
            match oldest {
                Some(k) => {
                    self.map.remove(&k);
                }
                // 残りがすべて待っているものなら、上限を超えたままにする
                None => break,
            }
        }
    }
}

/// 描く仕事 1 つ
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Job {
    pub source: Source,
    pub scale: Scale,
    /// あれば WebView を呼ばず、この SVG から画像にするだけ
    pub svg: Option<Arc<str>>,
}

struct Queued {
    job: Job,
    /// 最後に頼まれたフレーム
    frame: u64,
    /// 同じフレームの中での頼まれた順（画面の上にある行が先）
    seq: u64,
}

/// 描く順番。pop は、新しいフレームで頼まれたもの（＝いま見えているもの）を先に、
/// 同じフレームなら先に頼まれたもの（＝上にあるもの）を返す。同じ `Source` は 1 つだけ持つ
#[derive(Default)]
struct Queue {
    items: HashMap<Source, Queued>,
    seq: u64,
}

impl Queue {
    /// 頼む。新しく入れたら true。同じ `Source` が既にあれば、印と倍率だけ更新する
    fn want(&mut self, job: Job, frame: u64) -> bool {
        self.seq += 1;
        let seq = self.seq;
        match self.items.get_mut(&job.source) {
            Some(q) => {
                // 後のフレームで頼み直されたら、そのフレームでの順にする。同じフレームでの頼み直しは順を変えない
                if frame > q.frame {
                    q.frame = frame;
                    q.seq = seq;
                }
                q.job = job;
                false
            }
            None => {
                self.items
                    .insert(job.source.clone(), Queued { job, frame, seq });
                true
            }
        }
    }

    fn pop(&mut self) -> Option<Job> {
        let key = self
            .items
            .iter()
            .max_by_key(|(_, q)| (q.frame, std::cmp::Reverse(q.seq)))
            .map(|(k, _)| k.clone())?;
        self.items.remove(&key).map(|q| q.job)
    }
}

/// 結果の表と待ち行列をまとめたもの
pub struct Book<I> {
    store: Store<I>,
    queue: Queue,
    /// 描いている最中のもの（取り出されて、まだ `finish` されていない）
    in_flight: Vec<Source>,
    frame: u64,
    /// 描く仕組みを起こせなかった（以後、新しい依頼はすべて失敗にする）
    killed: Option<String>,
}

/// 結果の表の上限（件）
pub const STORE_CAP: usize = 200;

impl<I: Clone> Book<I> {
    pub fn new(cap: usize) -> Self {
        Self {
            store: Store::new(cap),
            queue: Queue::default(),
            in_flight: Vec::new(),
            frame: 0,
            killed: None,
        }
    }

    /// 画面の描画のたびに 1 回。これ以後に頼むものが、いま見えているものとして先に描かれる
    pub fn next_frame(&mut self) {
        self.frame += 1;
    }

    /// 今の状態を見るだけ（頼まない・見た順も変えない）。見えていない図の行が、描くと高さ 0 になるかを決めるのに使う
    pub fn known(&self, source: &Source) -> Known {
        match self.store.map.get(source).map(|e| &e.state) {
            Some(State::Ready { .. }) => Known::Ready,
            Some(State::Pending) => Known::Pending,
            Some(State::Failed(_)) => Known::Failed,
            // 描く仕組みを起こせなかった後は、頼むとすぐ失敗にする（lookup と同じ）
            None if self.killed.is_some() => Known::Failed,
            None => Known::Unknown,
        }
    }

    /// 描けなかったものが 1 つでもあるか（描く仕組みを起こせなかった後も）。表は上限（STORE_CAP 件）までなので、
    /// ブロックの数によらない。無ければ、図・式のブロックごとに本文を写して状態を引かずに済む（rich_view の empty_tail_of）
    pub fn any_failed(&self) -> bool {
        self.killed.is_some()
            || self
                .store
                .map
                .values()
                .any(|e| matches!(e.state, State::Failed(_)))
    }

    /// 結果を求める。無ければ待ち行列に積む。戻り値の 2 つ目は、新しい仕事を待ち行列に入れたか（描く側を起こす印）
    pub fn lookup(&mut self, source: &Source, scale: Scale) -> (Seen<I>, bool) {
        let frame = self.frame;
        let killed = self.killed.clone();
        let busy = self.in_flight.contains(source);
        // 画像が無い倍率のとき、描き直す仕事（SVG があれば WebView を呼ばない）
        let mut want: Option<Job> = None;
        let seen = match self.store.touch(source) {
            Some(State::Ready {
                svg,
                size,
                baseline,
                hits,
                images,
            }) => {
                if let Some((_, image)) = images.iter().find(|(s, _)| *s == scale) {
                    return (
                        Seen::Ready {
                            image: image.clone(),
                            size: *size,
                            baseline: *baseline,
                            hits: hits.clone(),
                            exact: true,
                        },
                        false,
                    );
                }
                // ほかの倍率の画像（一番近いもの）を出しながら、この倍率で描き直す
                let nearest = images
                    .iter()
                    .min_by_key(|(s, _)| s.0.abs_diff(scale.0))
                    .map(|(_, i)| i.clone());
                if killed.is_none() && !busy {
                    want = Some(Job {
                        source: source.clone(),
                        scale,
                        svg: svg.clone(),
                    });
                }
                match nearest {
                    Some(image) => Seen::Ready {
                        image,
                        size: *size,
                        baseline: *baseline,
                        hits: hits.clone(),
                        // 描き直せない（止まった）なら、待っても変わらない
                        exact: killed.is_some(),
                    },
                    None => Seen::Pending,
                }
            }
            Some(State::Pending) => {
                if killed.is_none() && !busy {
                    // 待っているものは、いまのフレームで見えているものとして印を付け直す（倍率も最新にする）
                    want = Some(Job {
                        source: source.clone(),
                        scale,
                        svg: None,
                    });
                }
                Seen::Pending
            }
            Some(State::Failed(why)) => Seen::Failed(why.clone()),
            None => match killed {
                Some(why) => return (Seen::Failed(why), false),
                None => {
                    self.store.put(source.clone(), State::Pending);
                    want = Some(Job {
                        source: source.clone(),
                        scale,
                        svg: None,
                    });
                    Seen::Pending
                }
            },
        };
        // 取り出されて描いている最中のものは、頼み直さない（終わった後の次の描画で、足りなければ頼む）
        let woke = want.is_some_and(|job| self.queue.want(job, frame));
        (seen, woke)
    }

    /// 次に描く仕事を 1 つ取り出す（描く側が呼ぶ）
    pub fn next_job(&mut self) -> Option<Job> {
        let job = self.queue.pop()?;
        self.in_flight.push(job.source.clone());
        Some(job)
    }

    /// 仕事の結果を入れる（描く側が呼ぶ）。倍率違いの画像は、同じ依頼に足す
    pub fn finish(&mut self, job: &Job, result: Result<Done<I>, String>) {
        self.in_flight.retain(|s| *s != job.source);
        let state = match result {
            Ok(done) => {
                let (mut images, kept) = match self.store.map.get_mut(&job.source) {
                    Some(Entry {
                        state:
                            State::Ready {
                                images, baseline, ..
                            },
                        ..
                    }) => (std::mem::take(images), Some(*baseline)),
                    _ => (Vec::new(), None),
                };
                images.retain(|(s, _)| *s != job.scale);
                images.push((job.scale, done.image));
                State::Ready {
                    svg: done.svg,
                    size: done.size,
                    hits: done.hits,
                    // SVG から描き直した（倍率が変わった）ときの結果は、ベースラインを持たない。前のものを残す
                    baseline: kept.filter(|_| job.svg.is_some()).unwrap_or(done.baseline),
                    images,
                }
            }
            // 描き直しに失敗したときも、文字に戻す（そのままだと、毎回頼み直してしまう）
            Err(why) => State::Failed(why),
        };
        self.store.put(job.source.clone(), state);
    }

    /// 描く仕組みを起こせなかった。待っているものも、以後の新しい依頼もすべて失敗にする
    pub fn kill(&mut self, why: &str) {
        self.killed = Some(why.to_owned());
        self.queue.items.clear();
        for e in self.store.map.values_mut() {
            if matches!(e.state, State::Pending) {
                e.state = State::Failed(why.to_owned());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIGHT: Look = Look {
        dark: false,
        fg: 0x222222,
    };

    fn src(text: &str) -> Source {
        Source::new(Kind::Mermaid, text, LIGHT)
    }

    fn job(text: &str) -> Job {
        Job {
            source: src(text),
            scale: Scale::from_factor(1.),
            svg: None,
        }
    }

    fn no_hits() -> Arc<[Hit]> {
        Vec::new().into()
    }

    fn done(svg: &str, image: u32) -> Result<Done<u32>, String> {
        Ok(Done {
            svg: Some(svg.into()),
            hits: no_hits(),
            size: (10., 20.),
            baseline: 4.,
            image,
        })
    }

    #[test]
    fn エラーは空でない最初の行だけを見せる() {
        assert_eq!(
            error_line("Parse error on line 2:\n---^\nExpecting"),
            "Parse error on line 2:"
        );
        assert_eq!(error_line("Error: 壊れています\n  at x"), "壊れています");
        assert_eq!(error_line("\n  \n  二行目\n三行目"), "二行目");
        assert_eq!(error_line(""), "原因が分かりません");
        assert_eq!(
            failure_note("Error: Syntax error in text\nmermaid version 11"),
            "図を描けませんでした: Syntax error in text"
        );
    }

    #[test]
    fn 倍率は_025_刻みに切り上げて_1_から_4_に収める() {
        let q = |f: f32| Scale::from_factor(f).as_f32();
        assert_eq!(q(0.3), 1.);
        assert_eq!(q(1.), 1.);
        assert_eq!(q(1.01), 1.25);
        assert_eq!(q(1.25), 1.25);
        assert_eq!(q(1.5), 1.5);
        // 1.5 * 1.2 のような f32 の誤差で、1 段上がらない
        assert_eq!(q(1.25 * 1.2), 1.5);
        assert_eq!(q(2.01), 2.25);
        assert_eq!(q(9.), 4.);
        assert_eq!(q(f32::NAN), 1.);
        assert_eq!(q(f32::INFINITY), 1.);
        assert_eq!(Scale::from_factor(1.2), Scale::from_factor(1.25));
    }

    #[test]
    fn 図の鍵は文字色を見ない() {
        let a = Source::new(Kind::Mermaid, "x", Look { dark: true, fg: 1 });
        let b = Source::new(Kind::Mermaid, "x", Look { dark: true, fg: 2 });
        let c = Source::new(Kind::Mermaid, "x", Look { dark: false, fg: 1 });
        assert_eq!(a, b);
        assert_ne!(a, c);
    }

    #[test]
    fn 新しいフレームのものを先に描き_同じフレームなら先に頼んだ順() {
        let mut q = Queue::default();
        q.want(job("古い"), 1);
        q.want(job("上"), 2);
        q.want(job("下"), 2);
        assert_eq!(q.pop().unwrap().source.text.as_ref(), "上");
        assert_eq!(q.pop().unwrap().source.text.as_ref(), "下");
        assert_eq!(q.pop().unwrap().source.text.as_ref(), "古い");
        assert!(q.pop().is_none());
    }

    #[test]
    fn 後のフレームで頼み直すと印が新しくなる() {
        let mut q = Queue::default();
        q.want(job("a"), 1);
        q.want(job("b"), 1);
        // スクロールして、a だけが見えるままになった
        q.want(job("a"), 2);
        assert_eq!(q.pop().unwrap().source.text.as_ref(), "a");
        assert_eq!(q.pop().unwrap().source.text.as_ref(), "b");
    }

    #[test]
    fn 同じフレームでの頼み直しは順を変えない() {
        let mut q = Queue::default();
        q.want(job("a"), 3);
        q.want(job("b"), 3);
        assert!(!q.want(job("a"), 3));
        assert_eq!(q.pop().unwrap().source.text.as_ref(), "a");
    }

    #[test]
    fn 同じ_source_は_1_つだけ待ち_倍率は最新にする() {
        let mut q = Queue::default();
        assert!(q.want(job("a"), 1));
        let mut again = job("a");
        again.scale = Scale::from_factor(2.);
        assert!(!q.want(again, 2));
        let popped = q.pop().unwrap();
        assert_eq!(popped.scale, Scale::from_factor(2.));
        assert!(q.pop().is_none());
    }

    #[test]
    fn 上限を超えたら一番長く見ていないものから捨てる() {
        let mut book: Book<u32> = Book::new(2);
        let one = Scale::from_factor(1.);
        for (i, t) in ["a", "b", "c"].into_iter().enumerate() {
            book.lookup(&src(t), one);
            let j = book.next_job().unwrap();
            book.finish(&j, done("<svg/>", i as u32));
            if t == "b" {
                // a を見直して、b のほうが古くなる
                assert!(matches!(book.lookup(&src("a"), one).0, Seen::Ready { .. }));
            }
        }
        assert!(matches!(book.lookup(&src("a"), one).0, Seen::Ready { .. }));
        assert!(matches!(book.lookup(&src("c"), one).0, Seen::Ready { .. }));
        // b は捨てられたので、また待ちになる
        assert_eq!(book.lookup(&src("b"), one).0, Seen::Pending);
    }

    #[test]
    fn 待っているものは上限でも捨てない() {
        let mut book: Book<u32> = Book::new(1);
        let one = Scale::from_factor(1.);
        book.lookup(&src("a"), one);
        book.lookup(&src("b"), one);
        assert_eq!(book.store.map.len(), 2);
        let first = book.next_job().unwrap();
        let second = book.next_job().unwrap();
        book.finish(&first, done("<svg/>", 1));
        book.finish(&second, done("<svg/>", 2));
        // 2 つとも描けたあとで、上限の 1 つに収まる（新しい b が残る）
        assert_eq!(book.store.map.len(), 1);
        assert!(matches!(book.lookup(&src("b"), one).0, Seen::Ready { .. }));
    }

    #[test]
    fn 初回は待ちで頼み_終われば_ready_になり_2_回目は頼まない() {
        let mut book: Book<u32> = Book::new(10);
        let one = Scale::from_factor(1.);
        let (seen, woke) = book.lookup(&src("a"), one);
        assert_eq!(seen, Seen::Pending);
        assert!(woke);
        // 待っている間の頼み直しでは、描く側を起こし直さない
        assert!(!book.lookup(&src("a"), one).1);
        let j = book.next_job().unwrap();
        // 描いている最中は、頼み直さない
        assert_eq!(book.lookup(&src("a"), one), (Seen::Pending, false));
        assert!(book.next_job().is_none());
        book.finish(&j, done("<svg/>", 7));
        let (seen, woke) = book.lookup(&src("a"), one);
        assert_eq!(
            seen,
            Seen::Ready {
                image: 7,
                size: (10., 20.),
                baseline: 4.,
                hits: no_hits(),
                exact: true
            }
        );
        assert!(!woke);
        assert!(book.next_job().is_none());
    }

    #[test]
    fn 倍率が違えば_svg_から描き直し_それまでは近い画像を出す() {
        let mut book: Book<u32> = Book::new(10);
        let (one, two) = (Scale::from_factor(1.), Scale::from_factor(2.));
        book.lookup(&src("a"), one);
        let j = book.next_job().unwrap();
        book.finish(&j, done("<svg>a</svg>", 1));
        let (seen, woke) = book.lookup(&src("a"), two);
        assert_eq!(
            seen,
            Seen::Ready {
                image: 1,
                size: (10., 20.),
                baseline: 4.,
                hits: no_hits(),
                exact: false
            }
        );
        assert!(woke);
        let redo = book.next_job().unwrap();
        // SVG があるので WebView を呼ばない
        assert_eq!(redo.svg.as_deref(), Some("<svg>a</svg>"));
        assert_eq!(redo.scale, two);
        book.finish(&redo, done("<svg>a</svg>", 2));
        // どちらの倍率も持っている
        assert!(matches!(
            book.lookup(&src("a"), two).0,
            Seen::Ready { image: 2, .. }
        ));
        assert!(matches!(
            book.lookup(&src("a"), one).0,
            Seen::Ready { image: 1, .. }
        ));
        assert!(book.next_job().is_none());
    }

    #[test]
    fn 近い倍率の画像を選ぶ() {
        let mut book: Book<u32> = Book::new(10);
        let s = |f| Scale::from_factor(f);
        book.lookup(&src("a"), s(1.));
        let j = book.next_job().unwrap();
        book.finish(&j, done("<svg/>", 1));
        book.lookup(&src("a"), s(3.));
        let j = book.next_job().unwrap();
        book.finish(&j, done("<svg/>", 3));
        assert!(matches!(
            book.lookup(&src("a"), s(2.75)).0,
            Seen::Ready { image: 3, .. }
        ));
        assert!(matches!(
            book.lookup(&src("a"), s(1.25)).0,
            Seen::Ready { image: 1, .. }
        ));
    }

    #[test]
    fn 描けなかったものは失敗のまま頼み直さない() {
        let mut book: Book<u32> = Book::new(10);
        let one = Scale::from_factor(1.);
        book.lookup(&src("a"), one);
        let j = book.next_job().unwrap();
        book.finish(&j, Err("構文の誤り".into()));
        assert_eq!(
            book.lookup(&src("a"), one),
            (Seen::Failed("構文の誤り".into()), false)
        );
        assert!(book.next_job().is_none());
    }

    #[test]
    fn 描けなかったものがあるかを見る() {
        let mut book: Book<u32> = Book::new(1);
        let one = Scale::from_factor(1.);
        book.lookup(&src("a"), one);
        assert!(!book.any_failed(), "待っているだけ");
        let j = book.next_job().unwrap();
        book.finish(&j, Err("構文の誤り".into()));
        assert!(book.any_failed());
        // 表から捨てられれば、無いことになる（もう一度見えたら頼み直して、また失敗になる）
        book.lookup(&src("b"), one);
        let j = book.next_job().unwrap();
        book.finish(&j, done("<svg/>", 1));
        assert!(!book.any_failed());
        // 描く仕組みを起こせなかった後は、表に無くても失敗
        book.kill("WebView2 が無い");
        assert!(book.any_failed());
    }

    #[test]
    fn 見た目が違えば別の結果() {
        let mut book: Book<u32> = Book::new(10);
        let one = Scale::from_factor(1.);
        let dark = Source::new(Kind::Mermaid, "a", Look { dark: true, fg: 0 });
        book.lookup(&src("a"), one);
        let j = book.next_job().unwrap();
        book.finish(&j, done("<svg/>", 1));
        assert_eq!(book.lookup(&dark, one).0, Seen::Pending);
    }

    #[test]
    fn 起こせなかったら待ちも新しい依頼も失敗にする() {
        let mut book: Book<u32> = Book::new(10);
        let one = Scale::from_factor(1.);
        book.lookup(&src("a"), one);
        book.kill("WebView2 が無い");
        assert!(book.next_job().is_none());
        assert_eq!(
            book.lookup(&src("a"), one).0,
            Seen::Failed("WebView2 が無い".into())
        );
        assert_eq!(
            book.lookup(&src("b"), one),
            (Seen::Failed("WebView2 が無い".into()), false)
        );
    }

    #[test]
    fn 起こせなかった後も_描けている図はそのまま出す() {
        let mut book: Book<u32> = Book::new(10);
        let (one, two) = (Scale::from_factor(1.), Scale::from_factor(2.));
        book.lookup(&src("a"), one);
        let j = book.next_job().unwrap();
        book.finish(&j, done("<svg/>", 1));
        book.kill("止まった");
        // 倍率が違っても近い画像を出し、描き直しは頼まない
        assert_eq!(
            book.lookup(&src("a"), two),
            (
                Seen::Ready {
                    image: 1,
                    size: (10., 20.),
                    baseline: 4.,
                    hits: no_hits(),
                    exact: true
                },
                false
            )
        );
        assert!(book.next_job().is_none());
    }

    #[test]
    fn 倍率違いの描き直しでも式のベースラインを残す() {
        let mut book: Book<u32> = Book::new(10);
        let (one, two) = (Scale::from_factor(1.), Scale::from_factor(2.));
        book.lookup(&src("a"), one);
        let j = book.next_job().unwrap();
        book.finish(&j, done("<svg/>", 1));
        book.lookup(&src("a"), two);
        let redo = book.next_job().unwrap();
        assert!(redo.svg.is_some());
        // 描き直しの結果は、ベースラインを持たない（SVG からは分からない）
        let mut d = done("<svg/>", 2).unwrap();
        d.baseline = 0.;
        book.finish(&redo, Ok(d));
        assert!(matches!(
            book.lookup(&src("a"), two).0,
            Seen::Ready { image: 2, baseline, exact: true, .. } if baseline == 4.
        ));
    }

    #[test]
    fn html_の折り返す幅は_32_の倍数に切り下げて収める() {
        assert_eq!(html_width(640.), 640);
        assert_eq!(html_width(671.9), 640);
        assert_eq!(html_width(672.), 672);
        // 狭すぎる・広すぎる・数でないもの
        assert_eq!(html_width(10.), 160);
        assert_eq!(html_width(0.), 160);
        assert_eq!(html_width(5000.), 1600);
        assert_eq!(html_width(f32::NAN), 160);
    }

    fn html(width: u32, flips: u32, dir: &str, look: Look) -> Source {
        Source::new(
            Kind::Html {
                width,
                flips,
                dir: dir.into(),
            },
            "<b>x</b>",
            look,
        )
    }

    #[test]
    fn html_の鍵は幅_開け閉め_フォルダ_文字色_明暗で変わる() {
        let a = html(640, 0, "D:/m", Look { dark: false, fg: 1 });
        assert_eq!(a, html(640, 0, "D:/m", Look { dark: false, fg: 1 }));
        assert_ne!(a, html(672, 0, "D:/m", Look { dark: false, fg: 1 }));
        assert_ne!(a, html(640, 1, "D:/m", Look { dark: false, fg: 1 }));
        assert_ne!(a, html(640, 0, "D:/n", Look { dark: false, fg: 1 }));
        assert_ne!(a, html(640, 0, "D:/m", Look { dark: false, fg: 2 }));
        // 文字色が同じでも、明暗が違えばリンクの色が違うので別
        assert_ne!(a, html(640, 0, "D:/m", Look { dark: true, fg: 1 }));
    }

    #[test]
    fn html_は倍率が変わったら_svg_が無いので撮り直す() {
        let mut book: Book<u32> = Book::new(10);
        let (one, two) = (Scale::from_factor(1.), Scale::from_factor(2.));
        let s = html(640, 0, "", LIGHT);
        book.lookup(&s, one);
        let j = book.next_job().unwrap();
        let hit = Hit {
            x: 1.,
            y: 2.,
            w: 3.,
            h: 4.,
            action: HitAction::Link("https://a.jp".into()),
        };
        book.finish(
            &j,
            Ok(Done {
                svg: None,
                hits: vec![hit.clone()].into(),
                size: (640., 30.),
                baseline: 0.,
                image: 1,
            }),
        );
        // 押せる所も、画像といっしょに返る
        match book.lookup(&s, one).0 {
            Seen::Ready { hits, exact, .. } => {
                assert!(exact);
                assert_eq!(&*hits, &[hit]);
            }
            other => panic!("{other:?}"),
        }
        // 別の倍率: 近い画像を出しながら、撮り直す（SVG が無いので WebView を呼ぶ仕事になる）
        let (seen, woke) = book.lookup(&s, two);
        assert!(matches!(seen, Seen::Ready { exact: false, .. }));
        assert!(woke);
        let redo = book.next_job().unwrap();
        assert!(redo.svg.is_none());
        assert_eq!(redo.scale, two);
    }
    #[test]
    fn 式の鍵は文字色を見て明暗を見ない() {
        let m = |look| Source::new(Kind::Math { display: false }, "x", look);
        let a = m(Look { dark: true, fg: 1 });
        // 明暗が違っても同じ（式の色は文字色だけで決まる）
        assert_eq!(a, m(Look { dark: false, fg: 1 }));
        // 文字色が違えば別
        assert_ne!(a, m(Look { dark: true, fg: 2 }));
        // 行の式と文中の式は別
        assert_ne!(
            a,
            Source::new(
                Kind::Math { display: true },
                "x",
                Look { dark: true, fg: 1 }
            )
        );
    }
}
