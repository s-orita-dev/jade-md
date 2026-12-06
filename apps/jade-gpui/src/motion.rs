//! 画面の出し入れの動き（Electron 版の motion.css）。設定「動き」（`motion`）がオンで、Windows の「アニメーション効果」も
//! オンのときだけ付ける（prefs::motion）。付けるのは出るときだけで、閉じるときはすぐ消す（Electron 版と同じ。サイドバーと情報パネルは両方向に動かす）。
//! 時間は motion.css の --mo-fast（0.09 秒）・--mo（0.14 秒）・--mo-panel（0.18 秒）。曲線の --mo-ease
//! （cubic-bezier(.2, 0, 0, 1)。出だしが速く、終わりがゆっくり）は、GPUI の ease_out_quint で近づける

use std::time::Duration;

use gpui::{
    Animation, AnimationExt, AnyElement, ElementId, IntoElement, ParentElement, Styled, div, px,
};

/// 出方（motion.css の @keyframes）
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Appear {
    /// 上から 4px 下りてくる（右クリックのメニュー。mo-drop・--mo）
    Drop,
    /// 上から 6px 下りてくる（コマンドパレット。mo-pop-down・--mo）
    PopDown,
    /// 下から 10px 上がってくる（お知らせ。mo-rise・--mo-panel）
    Rise,
    /// 左から 4px 寄ってくる（右に開くサブメニュー。mo-side・--mo）
    Side,
    /// 6px 下から浮かび上がる（ダイアログ。mo-pop・--mo-panel。縮み scale(.98) は付けない: GPUI の要素は拡げ縮めできない）
    Pop,
    /// 薄く出すだけ（画像の拡大・設定のページ。mo-fade・--mo）
    Fade,
    /// 薄く出すだけ（コマンドパレットの入力欄。mo-fade・--mo-fast）
    FadeFast,
}

impl Appear {
    /// 動かす時間（ミリ秒）と、始まりの横・縦のずれ（px）
    fn spec(self) -> (u64, f32, f32) {
        match self {
            Appear::Drop => (140, 0., -4.),
            Appear::PopDown => (140, 0., -6.),
            Appear::Rise => (180, 0., 10.),
            Appear::Side => (140, -4., 0.),
            Appear::Pop => (180, 0., 6.),
            Appear::Fade => (140, 0., 0.),
            Appear::FadeFast => (90, 0., 0.),
        }
    }

    /// motion.css の @keyframes の名前（E2E が、始まった動きを名前で見る）
    fn name(self) -> &'static str {
        match self {
            Appear::Drop => "mo-drop",
            Appear::PopDown => "mo-pop-down",
            Appear::Rise => "mo-rise",
            Appear::Side => "mo-side",
            Appear::Pop => "mo-pop",
            Appear::Fade | Appear::FadeFast => "mo-fade",
        }
    }

    fn animation(self) -> Animation {
        Animation::new(Duration::from_millis(self.spec().0)).with_easing(gpui::ease_out_quint())
    }
}

/// 動きを付けてよいか（設定「動き」と Windows の設定）。この画面の動きは、すべてここで決める
fn allowed() -> bool {
    // E2E のときは、ケースが動きを頼まなければ付けない（Electron 版の E2E が motion.css を外して回すのと同じ。app/e2e）。
    // 頼んだときは、テストを回す PC の「アニメーション効果」を問わず、ケースが真似た値（e2e_set_system）を使う
    // （Electron 版の E2E が prefers-reduced-motion を no-preference に決めて回すのと同じ。CI の PC は設定がオフのことがある）
    if crate::app::e2e::enabled() {
        return crate::app::e2e::motion_on()
            && crate::prefs::bool_or("motion", true)
            && E2E_SYSTEM.with(std::cell::Cell::get);
    }
    crate::prefs::motion()
}

/// 動きを付けるか（設定「動き」・Windows の設定がオンで、起動の直後でない）
fn moving() -> bool {
    allowed() && !booting()
}

/// `el` を、出るときに動かす。動きを付けないとき（設定・Windows の設定・起動の直後）はそのまま返す。
/// `el` は外側の箱で包み、その箱の透明度と位置（サイドバーは幅）を動かす（中の要素の位置の決め方は変えない）
pub fn appear(el: impl IntoElement, id: impl Into<ElementId>, how: Appear) -> AnyElement {
    if !moving() {
        return el.into_any_element();
    }
    let (_, dx, dy) = how.spec();
    let id = id.into();
    let key = e2e_key(&id);
    div()
        .child(el)
        .with_animation(id, how.animation(), move |d, t| {
            e2e_note(key.as_deref(), how.name(), t, None);
            d.opacity(t).ml(px(dx * (1. - t))).mt(px(dy * (1. - t)))
        })
        .into_any_element()
}

/// `el` そのものを、出るときに薄い所から濃くする（ずれは付けない）。包む箱を足さないので、
/// 窓いっぱいの層（画像の拡大）や、決まった大きさの欄にも使える
pub fn fade_in<E: Styled + IntoElement + 'static>(
    el: E,
    id: impl Into<ElementId>,
    how: Appear,
) -> AnyElement {
    if !moving() {
        return el.into_any_element();
    }
    let id = id.into();
    let key = e2e_key(&id);
    el.with_animation(id, how.animation(), move |d, t| {
        e2e_note(key.as_deref(), how.name(), t, None);
        d.opacity(t)
    })
    .into_any_element()
}

/// ダイアログを幕の上に出す（motion.css 51・52 行）: 箱は 6px 下から浮かび上がり（mo-pop）、幕は薄い所から濃くなる
/// （mo-fade）。どちらも --mo-panel（0.18 秒）。`card` は幕の中で流れに沿って置く箱（top でずらすので、absolute にしない）。
/// `name` は動きの状態を持つ名前（ダイアログごとに別にする）
pub fn dialog<O, C>(overlay: O, card: C, name: &'static str) -> AnyElement
where
    O: ParentElement + Styled + IntoElement + 'static,
    C: Styled + IntoElement + 'static,
{
    if !moving() {
        return overlay.child(card).into_any_element();
    }
    let (_, _, dy) = Appear::Pop.spec();
    let card = card.with_animation((name, 0usize), Appear::Pop.animation(), move |el, t| {
        e2e_note(Some(name), Appear::Pop.name(), t, None);
        el.opacity(t).top(px(dy * (1. - t)))
    });
    let backdrop = crate::app::e2e::enabled().then(|| format!("{name}:backdrop"));
    overlay
        .child(card)
        .with_animation((name, 1usize), Appear::Pop.animation(), move |el, t| {
            // 幕（Electron 版の ::backdrop の mo-fade）
            e2e_note(backdrop.as_deref(), Appear::Fade.name(), t, None);
            el.opacity(t)
        })
        .into_any_element()
}

/// 横に出し入れするパネルの端（サイドバーは左、情報パネルは右）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edge {
    Left,
    Right,
}

/// パネルごとの、開いているかと、最後に開け閉めした時刻（起動してから 1 度も開け閉めしていなければ None）と、
/// 前の描画で動きを付けない（共有モード中）としたか
type PanelStates =
    std::collections::HashMap<&'static str, (bool, Option<std::time::Instant>, bool)>;

thread_local! {
    /// GPUI の画面は 1 つのスレッドで動く
    static PANELS: std::cell::RefCell<PanelStates> = Default::default();
}

/// `key` のパネルを `open` で描くときの、最後に開け閉めした時刻（動きの始まり）。前の描画と開閉が替わっていれば今にする。
/// 最初の描画で見た開閉は、開け閉めしたことにしない（None のまま）。Electron 版は起動の処理が済むまで（body.booted。
/// app.js 138 行）パネルに遷移を付けないので、前回の開閉のまま、動かさずに出す（motion.css 68・69 行）。
/// 最初の描画の時刻を覚えると、その後 0.18 秒の間の描画が、開く・閉じる動きになる。
/// `instant`（共有モード中）の描画と、その次の描画（共有モードを終えたとき）の開け閉めは動かさない。Electron 版は
/// 共有モードに入るとき、他のメモ名が並ぶサイドバーをすぐ隠し、終えたときもすぐ戻す（motion.css 64〜68 行の
/// `body.booted:not(.sharing, .share-ending)`。share-ending は share.js が終えた後の 1 コマだけ付ける）
fn panel_since(
    panels: &mut PanelStates,
    key: &'static str,
    open: bool,
    instant: bool,
    now: std::time::Instant,
) -> Option<std::time::Instant> {
    match panels.get(key).copied() {
        // 共有モードに入ったら、動いている途中の開け閉めも止める
        Some((was, _, _)) if was == open && instant => {
            panels.insert(key, (open, None, true));
            None
        }
        Some((was, at, _)) if was == open => {
            panels.insert(key, (open, at, false));
            at
        }
        Some((_, _, before)) if instant || before => {
            panels.insert(key, (open, None, instant));
            None
        }
        Some(_) => {
            panels.insert(key, (open, Some(now), false));
            Some(now)
        }
        None => {
            panels.insert(key, (open, None, instant));
            None
        }
    }
}

/// 横に出し入れするパネル（サイドバー・情報パネル。Electron 版の margin-left・margin-right の transition。0.18 秒）。
/// 開くときも閉じるときも動かす。幅は変えずに、包む箱の幅を広げ・狭めて、端の帯の下から出し入れする
/// （サイドバーは中身を右に寄せて左へ、情報パネルは左に寄せて右へ抜ける）。閉じ終えたら None。
/// 最初の描画（起動）と、設定「動き」がオフのときは動かさない。`instant`（共有モード中）のときと、それを終えたときも動かさない
pub fn panel(
    key: &'static str,
    open: bool,
    instant: bool,
    w: f32,
    edge: Edge,
    render: impl FnOnce() -> AnyElement,
    window: &gpui::Window,
) -> Option<AnyElement> {
    let since = PANELS.with(|p| {
        panel_since(
            &mut p.borrow_mut(),
            key,
            open,
            instant,
            std::time::Instant::now(),
        )
    });
    let t = match since {
        Some(at) if allowed() => panel_progress(at.elapsed()),
        _ => 1.,
    };
    let kind = if open { "panel-open" } else { "panel-close" };
    if t >= 1. {
        e2e_note(Some(key), kind, 1., Some(if open { 1. } else { 0. }));
        return open.then(render);
    }
    window.request_animation_frame();
    let e = gpui::ease_out_quint()(t);
    let k = if open { e } else { 1. - e };
    // 曲線を通した値ではなく、時間の進みを残す。曲線（ease_out_quint）は f32 では t が 0.97 ほどで 1.0 になるが、
    // その後も t が 1 になるまでは包む箱を描く（閉じるときは幅 0 の箱が残る）ので、1 を「動き終えた」にするため
    e2e_note(Some(key), kind, t, Some(k));
    let wrap = div()
        .flex_none()
        .h_full()
        .flex()
        .overflow_hidden()
        .w(px(w * k));
    let wrap = match edge {
        Edge::Left => wrap.justify_end(),
        Edge::Right => wrap.justify_start(),
    };
    Some(wrap.child(render()).into_any_element())
}

thread_local! {
    /// マウスを乗せている項目と、乗せた・離した時刻（項目の名前 → (乗せているか, 時刻)）
    static HOVERS: std::cell::RefCell<std::collections::HashMap<gpui::SharedString, (bool, std::time::Instant)>> =
        Default::default();
}

/// マウスを乗せたときの地の色を、0.09 秒かけて移す（motion.css の --mo-colors。background-color var(--mo-fast) ease-out）。
/// GPUI の hover はすぐ切り替わるので、乗せた・離した時刻を覚えて、透明から `color` までを混ぜて描く。
/// `key` は項目ごとに決まる名前（同じ名前の項目は一緒に動く）。移っている間だけ次の描画を頼む。
/// 設定「動き」がオフなら、GPUI の hover（すぐ切り替わる）にする
pub fn hover_bg(
    el: gpui::Stateful<gpui::Div>,
    key: impl Into<gpui::SharedString>,
    color: gpui::Rgba,
) -> gpui::Stateful<gpui::Div> {
    hover_fade(el, key, Fade::Bg(color), |s| s)
}

/// 乗せたときに移す色（地の色は透明から、枠の色はふだんの色から）
#[derive(Debug, Clone, Copy)]
pub enum Fade {
    Bg(gpui::Rgba),
    /// ふだんの地の色（`rest`）から移す
    BgFrom {
        rest: gpui::Rgba,
        hover: gpui::Rgba,
    },
    Border {
        rest: gpui::Rgba,
        hover: gpui::Rgba,
    },
}

/// 乗せた・離したときに、色を 0.09 秒かけて移す（hover_bg の中身。枠の色にも使う）。
/// 乗っているかは、描くときにマウスの位置が項目の中かで見る（GPUI の on_hover は 1 つの項目に 1 回しか付けられず、
/// 一覧の行はフルパスの表示に使っているため）。乗せた・離したで描き直させるのは GPUI の hover（見た目は変えない）
/// `instant` は、乗せたときにすぐ変える見た目（文字の色など。移さない）
pub fn hover_fade(
    el: gpui::Stateful<gpui::Div>,
    key: impl Into<gpui::SharedString>,
    fade: Fade,
    instant: impl Fn(gpui::StyleRefinement) -> gpui::StyleRefinement + 'static,
) -> gpui::Stateful<gpui::Div> {
    use gpui::{InteractiveElement, ParentElement};
    if !allowed() {
        return match fade {
            Fade::Bg(c) => el.hover(move |s| instant(s).bg(c)),
            Fade::BgFrom { rest, hover } => el.bg(rest).hover(move |s| instant(s).bg(hover)),
            Fade::Border { rest, hover } => el
                .border_color(rest)
                .hover(move |s| instant(s).border_color(hover)),
        };
    }
    let key = key.into();
    let state = HOVERS.with(|h| h.borrow().get(&key).copied());
    let (k, moving) = match state {
        None => (0., false),
        Some((on, at)) => {
            let t = hover_progress(at.elapsed());
            // ease-out（出だしが速い）
            let e = 1. - (1. - t) * (1. - t);
            // E2E: 色が移っている途中か（motion.css の --mo-colors の transition）
            let note = crate::app::e2e::enabled().then(|| format!("hover:{key}"));
            e2e_note(note.as_deref(), "mo-colors", e, None);
            (if on { e } else { 1. - e }, t < 1.)
        }
    };
    // GPUI の hover（すぐ変える見た目だけ）は、乗せた・離したで描き直させるためにも置く
    let el = el.hover(instant);
    let el = match fade {
        Fade::Bg(c) if k > 0. => el.bg(gpui::Rgba { a: c.a * k, ..c }),
        Fade::Bg(_) => el,
        Fade::BgFrom { rest, hover } => el.bg(mix(rest, hover, k)),
        Fade::Border { rest, hover } => el.border_color(mix(rest, hover, k)),
    };
    el.child(
        gpui::canvas(
            |_, _, _| (),
            move |bounds, _, window, _| {
                let on = bounds.contains(&window.mouse_position());
                let changed = HOVERS.with(|h| {
                    let mut h = h.borrow_mut();
                    if h.get(&key).is_some_and(|s| s.0) == on {
                        return false;
                    }
                    // 離れて移り終えた項目は覚えておかない（表が増え続けないように）
                    h.retain(|_, (on, at)| *on || hover_progress(at.elapsed()) < 1.);
                    h.insert(key.clone(), (on, std::time::Instant::now()));
                    true
                });
                if changed || moving {
                    window.request_animation_frame();
                }
            },
        )
        .absolute()
        .size_full(),
    )
}

/// 2 つの色を混ぜる（`k` が 0 なら `a`、1 なら `b`）
fn mix(a: gpui::Rgba, b: gpui::Rgba, k: f32) -> gpui::Rgba {
    let m = |x: f32, y: f32| x + (y - x) * k;
    gpui::Rgba {
        r: m(a.r, b.r),
        g: m(a.g, b.g),
        b: m(a.b, b.b),
        a: m(a.a, b.a),
    }
}

/// 乗せた・離してからの時間の、色の移りの進み（0〜1。--mo-fast の 0.09 秒で 1）
fn hover_progress(elapsed: Duration) -> f32 {
    (elapsed.as_secs_f32() / 0.09).min(1.)
}

/// 開け閉めしてからの時間の、動きの進み（0〜1。--mo-panel の 0.18 秒で 1）
fn panel_progress(elapsed: Duration) -> f32 {
    (elapsed.as_secs_f32() / 0.18).min(1.)
}

/// 起動の直後か（Electron 版は body.booted が付くまで、前回開いていたパネルを動かさない）。
/// 最初に呼ばれてから 1 秒の間を起動の直後とする
fn booting() -> bool {
    use std::sync::OnceLock;
    use std::time::Instant;
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed() < Duration::from_secs(1)
}

// ---------- E2E（tools/e2e/cases/motion.test.mjs）が読む口。E2E でなければ何もしない ----------

/// E2E で読む、動き 1 つの記録（Electron 版の E2E が getAnimations() で読むもの）
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Track {
    /// 動きの名前（motion.css の @keyframes の名前。サイドバー・情報パネルは panel-open・panel-close）
    pub kind: &'static str,
    /// 最後の描画での進み（0〜1。1 なら動き終えて、ふだんと同じ形で描いている）。
    /// 出方（appear など）は曲線を通した値（GPUI の with_animation が渡す値で、1 になれば見た目はふだんと同じ）、
    /// パネルは時間の進み（1 になるまでは包む箱を描くため。曲線を通した値は k）
    pub t: f32,
    /// パネルの、包む箱の幅の割合（開いた幅に対する。パネルでなければ None）
    pub k: Option<f32>,
    /// 始まった回数（e2e_clear からの）
    pub starts: u32,
}

thread_local! {
    /// 動きの名前（要素の id）→ 記録
    static E2E_TRACKS: std::cell::RefCell<std::collections::BTreeMap<String, Track>> =
        Default::default();
    /// E2E で真似る、Windows の「アニメーション効果」（既定はオン）
    static E2E_SYSTEM: std::cell::Cell<bool> = const { std::cell::Cell::new(true) };
}

/// E2E のときだけ、動きを記録する名前（ふつうの起動では None で、何も覚えない）
fn e2e_key(id: &ElementId) -> Option<String> {
    crate::app::e2e::enabled().then(|| id.to_string())
}

/// 描くたびに、動きの進みを記録する（`key` が None か、E2E でなければ何もしない）
fn e2e_note(key: Option<&str>, kind: &'static str, t: f32, k: Option<f32>) {
    let Some(key) = key.filter(|_| crate::app::e2e::enabled()) else {
        return;
    };
    E2E_TRACKS.with(|m| {
        let mut m = m.borrow_mut();
        let prev = m.get(key);
        let starts = prev.map_or(0, |p| p.starts)
            + u32::from(is_start(prev.map(|p| (p.kind, p.t)), kind, t));
        m.insert(key.to_owned(), Track { kind, t, k, starts });
    });
}

/// 前の描画の記録（名前と進み）から見て、今の描画で動きが始まったか。
/// 動いている途中（進みが 1 未満）で、初めて見た・名前が替わった・進みが戻った（出し直した）ときに始まりと数える。
/// 最初から動き終えている描画（起動の最初の描画・動きを付けないとき）は、始まりと数えない
fn is_start(prev: Option<(&str, f32)>, kind: &str, t: f32) -> bool {
    t < 1. && prev.is_none_or(|(pk, pt)| pk != kind || t < pt)
}

/// これまでの記録（名前の順）
/// 乗せたときの色の動き（hover:…）の進みは、描いたときの値でなく、今の時間から出す。色の動きは描くたびに書き足すので、
/// 動いている途中で項目が描かれなくなると（ほかの所だけ描き直すとき）、途中の値のまま残り、終わらない動きに見えていた
pub(crate) fn e2e_tracks() -> Vec<(String, Track)> {
    let hovers = HOVERS.with(|h| h.borrow().clone());
    E2E_TRACKS.with(|m| {
        m.borrow()
            .iter()
            .map(|(k, v)| {
                let mut v = v.clone();
                if let Some(key) = k.strip_prefix("hover:") {
                    // 覚えていなければ、移り終えて消した後
                    let t = hovers
                        .get(key)
                        .map_or(1., |(_, at)| hover_progress(at.elapsed()));
                    v.t = 1. - (1. - t) * (1. - t);
                }
                (k.clone(), v)
            })
            .collect()
    })
}

/// 始まった回数を 0 に戻す（進みは残す。続けて描いた動きを、始まりと数え違えないように）
pub(crate) fn e2e_clear() {
    E2E_TRACKS.with(|m| m.borrow_mut().values_mut().for_each(|t| t.starts = 0));
}

/// Windows の「アニメーション効果」がオン・オフのときを真似る（E2E のときだけ効く）
pub(crate) fn e2e_set_system(on: bool) {
    E2E_SYSTEM.with(|s| s.set(on));
}

/// 動きを付けてよいか（設定と、E2E で真似た Windows の設定）と、起動の直後か
pub(crate) fn e2e_status() -> (bool, bool) {
    (allowed(), booting())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// E2E の記録: 動いている途中で、初めて見た・名前が替わった・進みが戻ったときだけ、始まりと数える
    #[test]
    fn start_is_counted_when_progress_restarts() {
        // 初めて見た動きが途中なら始まり、最初から動き終えていれば（起動の最初の描画）始まりではない
        assert!(is_start(None, "mo-pop", 0.));
        assert!(!is_start(None, "panel-open", 1.));
        // 進んでいる間・動き終えた後は数えない
        assert!(!is_start(Some(("mo-pop", 0.2)), "mo-pop", 0.5));
        assert!(!is_start(Some(("mo-pop", 1.)), "mo-pop", 1.));
        // 出し直した（進みが戻った）・開け閉めの向きが替わった
        assert!(is_start(Some(("mo-pop", 1.)), "mo-pop", 0.1));
        assert!(is_start(Some(("panel-close", 0.3)), "panel-open", 0.4));
    }

    /// 時間とずれは Electron 版の motion.css と同じ
    #[test]
    fn mix_goes_between() {
        let a = gpui::Rgba {
            r: 0.,
            g: 0.,
            b: 0.,
            a: 1.,
        };
        let b = gpui::Rgba {
            r: 1.,
            g: 0.5,
            b: 0.,
            a: 1.,
        };
        assert_eq!(mix(a, b, 0.), a);
        assert_eq!(mix(a, b, 1.), b);
        assert_eq!(mix(a, b, 0.5).r, 0.5);
    }

    #[test]
    fn hover_takes_mo_fast() {
        assert_eq!(hover_progress(Duration::ZERO), 0.);
        assert_eq!(hover_progress(Duration::from_millis(45)), 0.5);
        assert_eq!(hover_progress(Duration::from_millis(200)), 1.);
    }

    /// 起動の最初の描画で見た開閉は、開け閉めしたことにしない（次の描画で動き出さない）。開け閉めすれば、そこから動く
    #[test]
    fn panel_does_not_move_from_first_frame() {
        let t0 = std::time::Instant::now();
        let later = t0 + Duration::from_millis(50);
        let mut panels = PanelStates::default();
        // 最初の描画（前回閉じていた・開いていた）と、その 50ms 後の描画
        assert_eq!(panel_since(&mut panels, "sidebar", false, false, t0), None);
        assert_eq!(
            panel_since(&mut panels, "sidebar", false, false, later),
            None
        );
        assert_eq!(
            panel_since(&mut panels, "info-panel", true, false, t0),
            None
        );
        assert_eq!(
            panel_since(&mut panels, "info-panel", true, false, later),
            None
        );
        // 開け閉めした描画から動き、その後の描画も同じ時刻から数える
        let toggled = later + Duration::from_millis(10);
        assert_eq!(
            panel_since(&mut panels, "sidebar", true, false, toggled),
            Some(toggled)
        );
        assert_eq!(
            panel_since(
                &mut panels,
                "sidebar",
                true,
                false,
                toggled + Duration::from_millis(30)
            ),
            Some(toggled)
        );
    }

    /// 共有モードに入るときはサイドバーをすぐ隠し、終えたときもすぐ戻す（motion.css 64〜68 行）。
    /// その後のふつうの開け閉めは、また動く
    #[test]
    fn panel_does_not_move_into_and_out_of_sharing() {
        let t0 = std::time::Instant::now();
        let at = |ms| t0 + Duration::from_millis(ms);
        let mut panels = PanelStates::default();
        assert_eq!(
            panel_since(&mut panels, "sidebar", true, false, at(0)),
            None
        );
        // 共有モードに入った描画（閉じる）と、その間の描画
        assert_eq!(
            panel_since(&mut panels, "sidebar", false, true, at(10)),
            None
        );
        assert_eq!(
            panel_since(&mut panels, "sidebar", false, true, at(20)),
            None
        );
        // 終えた描画（開く）。共有モードではないが、前の描画が共有モードなので動かさない
        assert_eq!(
            panel_since(&mut panels, "sidebar", true, false, at(30)),
            None
        );
        // ふつうに閉じると動く
        assert_eq!(
            panel_since(&mut panels, "sidebar", false, false, at(40)),
            Some(at(40))
        );
        // 閉じる途中で共有モードに入ると、動きを止める
        assert_eq!(
            panel_since(&mut panels, "sidebar", false, true, at(50)),
            None
        );
    }

    #[test]
    fn panel_takes_mo_panel() {
        assert_eq!(panel_progress(Duration::ZERO), 0.);
        assert_eq!(panel_progress(Duration::from_millis(90)), 0.5);
        assert_eq!(panel_progress(Duration::from_millis(500)), 1.);
    }

    #[test]
    fn specs_match_motion_css() {
        // （時間, 横のずれ, 縦のずれ）。motion.css 21〜31 行・44〜55 行
        assert_eq!(Appear::Drop.spec(), (140, 0., -4.));
        assert_eq!(Appear::PopDown.spec(), (140, 0., -6.));
        assert_eq!(Appear::Rise.spec(), (180, 0., 10.));
        // 右に開くサブメニューは左から 4px（mo-side・--mo）、ダイアログは 6px 下から（mo-pop・--mo-panel）
        assert_eq!(Appear::Side.spec(), (140, -4., 0.));
        assert_eq!(Appear::Pop.spec(), (180, 0., 6.));
        // 薄く出すだけ（mo-fade）: 画像の拡大・設定のページは --mo、パレットの入力欄は --mo-fast
        assert_eq!(Appear::Fade.spec(), (140, 0., 0.));
        assert_eq!(Appear::FadeFast.spec(), (90, 0., 0.));
    }
}
