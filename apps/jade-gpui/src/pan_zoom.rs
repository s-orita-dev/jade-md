//! 画像の拡大・移動の計算（Electron 版の panzoom.js。GPUI に依存しない部分）。
//! - ホイール: 縦スクロール（Shift で横）。Ctrl+ホイール: マウスの位置を中心に拡大・縮小
//! - ドラッグ: 移動。ダブルクリック: 全体表示 ⇔ 100%
//! - 「全体表示」の間は、枠の大きさが変わっても全体が収まるように合わせ直す。
//!   自分で拡大・移動したあとは、枠の大きさが変わっても倍率と位置を変えない（見ていた所が動かないように）

pub const MIN_SCALE: f32 = 0.05;
pub const MAX_SCALE: f32 = 32.;
/// ホイール 1 刻み・＋ − ボタンの倍率
pub const WHEEL_STEP: f32 = 1.2;
/// これより動いたら、クリックではなくドラッグとみなす（px）
pub const DRAG_THRESHOLD: f32 = 4.;

/// 拡大・移動の状態。位置は枠の左上からの、画像の左上の位置（px）
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PanZoom {
    pub scale: f32,
    pub x: f32,
    pub y: f32,
    /// 全体表示のままか（枠の大きさが変わったら合わせ直す）
    pub fitted: bool,
    /// 画像の元の大きさ
    natural: (f32, f32),
    /// 枠の大きさ
    stage: (f32, f32),
}

fn clamp(s: f32) -> f32 {
    s.clamp(MIN_SCALE, MAX_SCALE)
}

impl PanZoom {
    /// 全体表示で始める（枠の大きさが分かるまでは等倍）
    pub fn new(natural: (f32, f32)) -> Self {
        Self {
            scale: 1.,
            x: 0.,
            y: 0.,
            fitted: true,
            natural: (natural.0.max(1.), natural.1.max(1.)),
            stage: (0., 0.),
        }
    }

    /// 画像の元の大きさを替える（ファイルが書き換わった）。倍率と位置はそのまま。全体表示の間は、合わせ直す
    pub fn set_natural(&mut self, natural: (f32, f32)) {
        self.natural = (natural.0.max(1.), natural.1.max(1.));
        if self.fitted {
            self.fit();
        }
    }

    /// 枠の大きさを伝える（全体表示の間は、合わせ直す）
    pub fn set_stage(&mut self, w: f32, h: f32) {
        if self.stage == (w, h) {
            return;
        }
        self.stage = (w, h);
        if self.fitted {
            self.fit();
        }
    }

    /// 画像の元の大きさ
    pub fn natural(&self) -> (f32, f32) {
        self.natural
    }

    /// 枠の大きさ
    pub fn stage(&self) -> (f32, f32) {
        self.stage
    }

    /// 画像の大きさ（いまの倍率）
    pub fn size(&self) -> (f32, f32) {
        (self.natural.0 * self.scale, self.natural.1 * self.scale)
    }

    fn center(&self) -> (f32, f32) {
        (self.stage.0 / 2., self.stage.1 / 2.)
    }

    /// 全体が収まる倍率（小さい画像は、等倍より大きくしない）にして、中央に置く
    pub fn fit(&mut self) {
        let ((w, h), (sw, sh)) = (self.natural, self.stage);
        if sw <= 0. || sh <= 0. {
            return;
        }
        let scale = clamp((sw / w).min(sh / h).min(1.));
        *self = Self {
            scale,
            x: (sw - w * scale) / 2.,
            y: (sh - h * scale) / 2.,
            fitted: true,
            ..*self
        };
    }

    /// 枠の中の点 `at` を動かさずに、倍率を `scale` にする
    pub fn zoom_to(&mut self, scale: f32, at: (f32, f32)) {
        let next = clamp(scale);
        let k = next / self.scale;
        self.x = at.0 - (at.0 - self.x) * k;
        self.y = at.1 - (at.1 - self.y) * k;
        self.scale = next;
        self.fitted = false;
    }

    /// 倍率を `factor` 倍にする（`at` が無ければ枠の真ん中を中心に）
    pub fn zoom_by(&mut self, factor: f32, at: Option<(f32, f32)>) {
        let at = at.unwrap_or_else(|| self.center());
        self.zoom_to(self.scale * factor, at);
    }

    /// 元の大きさ（100%）にする
    pub fn actual(&mut self, at: Option<(f32, f32)>) {
        let at = at.unwrap_or_else(|| self.center());
        self.zoom_to(1., at);
    }

    /// ダブルクリック: 全体表示なら、その位置を中心に 100% へ。それ以外は全体表示に戻す
    pub fn toggle(&mut self, at: (f32, f32)) {
        if self.fitted {
            self.actual(Some(at));
        } else {
            self.fit();
        }
    }

    /// ホイールでのスクロール。枠に収まらない向きだけ、端が枠の内側に入らない範囲でずらす
    /// （ブラウザのスクロールと同じく端で止まる）。すでに範囲の外にある（ドラッグで動かした）ときは、そこから外へは動かさない
    pub fn scroll_by(&mut self, dx: f32, dy: f32) {
        let (w, h) = self.size();
        let slide = |pos: f32, d: f32, size: f32, room: f32| {
            if size <= room {
                return pos;
            }
            let lo = (room - size).min(pos);
            let hi = pos.max(0.);
            (pos - d).clamp(lo, hi)
        };
        let x = slide(self.x, dx, w, self.stage.0);
        let y = slide(self.y, dy, h, self.stage.1);
        if (x, y) != (self.x, self.y) {
            (self.x, self.y) = (x, y);
            self.fitted = false;
        }
    }

    /// ドラッグでの移動（`start`: ドラッグを始めたときの位置、`d`: マウスの動いた量）
    pub fn drag(&mut self, start: (f32, f32), d: (f32, f32)) {
        self.x = start.0 + d.0;
        self.y = start.1 + d.1;
        self.fitted = false;
    }

    /// いま見えている範囲（元の画像の画素 sx, sy, sw, sh）。画像が枠の外にあれば None
    pub fn visible(&self) -> Option<(f32, f32, f32, f32)> {
        let (w, h) = self.natural;
        let sx = (-self.x / self.scale).max(0.);
        let sy = (-self.y / self.scale).max(0.);
        let ex = ((self.stage.0 - self.x) / self.scale).min(w);
        let ey = ((self.stage.1 - self.y) / self.scale).min(h);
        (ex > sx && ey > sy).then_some((sx, sy, ex - sx, ey - sy))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-3
    }

    #[test]
    fn fits_and_centers() {
        let mut z = PanZoom::new((2000., 1000.));
        z.set_stage(1000., 1000.);
        assert!(z.fitted);
        assert_eq!(z.scale, 0.5);
        assert_eq!((z.x, z.y), (0., 250.));
        // 小さい画像は等倍のまま真ん中に
        let mut s = PanZoom::new((100., 50.));
        s.set_stage(1000., 1000.);
        assert_eq!(s.scale, 1.);
        assert_eq!((s.x, s.y), (450., 475.));
        // 全体表示の間は、枠の大きさに合わせ直す
        z.set_stage(500., 1000.);
        assert_eq!(z.scale, 0.25);
    }

    #[test]
    fn zoom_keeps_point_under_mouse() {
        let mut z = PanZoom::new((2000., 1000.));
        z.set_stage(1000., 1000.);
        // マウスの下の画像の点（元の画像の画素）
        let at = (300., 400.);
        let px = ((at.0 - z.x) / z.scale, (at.1 - z.y) / z.scale);
        z.zoom_by(WHEEL_STEP, Some(at));
        assert!(!z.fitted);
        assert!(close((at.0 - z.x) / z.scale, px.0));
        assert!(close((at.1 - z.y) / z.scale, px.1));
        // 拡大したあとは、枠が変わっても倍率と位置は変えない
        let before = z;
        z.set_stage(800., 800.);
        assert_eq!((z.scale, z.x, z.y), (before.scale, before.x, before.y));
        // 上限・下限
        z.zoom_to(1000., (0., 0.));
        assert_eq!(z.scale, MAX_SCALE);
        z.zoom_to(0., (0., 0.));
        assert_eq!(z.scale, MIN_SCALE);
    }

    #[test]
    fn toggle_between_fit_and_actual() {
        let mut z = PanZoom::new((2000., 1000.));
        z.set_stage(1000., 1000.);
        z.toggle((500., 500.));
        assert_eq!(z.scale, 1.);
        assert!(!z.fitted);
        z.toggle((0., 0.));
        assert!(z.fitted);
        assert_eq!(z.scale, 0.5);
    }

    #[test]
    fn scroll_stops_at_edges() {
        let mut z = PanZoom::new((2000., 1000.));
        z.set_stage(1000., 1000.);
        z.actual(Some((0., 0.)));
        // 画像の左上を枠の左上に置く
        z.drag((0., 0.), (0., 0.));
        // 横は収まらないので動く。縦は収まるので動かない
        z.scroll_by(300., 300.);
        assert_eq!((z.x, z.y), (-300., 0.));
        // 右の端で止まる
        z.scroll_by(5000., 0.);
        assert_eq!(z.x, -1000.);
        z.scroll_by(-5000., 0.);
        assert_eq!(z.x, 0.);
    }

    #[test]
    fn visible_range() {
        let mut z = PanZoom::new((2000., 1000.));
        z.set_stage(1000., 500.);
        // 全体表示: 全体が見えている
        assert_eq!(z.visible(), Some((0., 0., 2000., 1000.)));
        z.actual(Some((0., 0.)));
        z.drag((0., 0.), (-500., -100.));
        assert_eq!(z.visible(), Some((500., 100., 1000., 500.)));
        // 枠の外
        z.drag((0., 0.), (5000., 0.));
        assert_eq!(z.visible(), None);
    }
}
