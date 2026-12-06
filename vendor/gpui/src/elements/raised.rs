// jade-rs: 囲み（`List` と `raised_scope`。`Window::collect_raised` を呼ぶ要素）の中で、ほかの子より後に描く要素（vendor/gpui/JADE.md）。
//   行から下へはみ出して描く物（コードブロックのコピーのボタン）が、後から描く次の行に隠れないようにする。
//   編集欄の上に浮く小窓（リンクのプレビュー）が、編集欄の後に描く紙の頭（題・タグの行）に隠れないようにする。
//   `deferred` は窓の全部の後に、切りを外して描くので、上に浮く物（検索の帯・小窓・確認の画面）の上にまで出る。
//   こちらは囲みの切りの中に収め、囲みの外の物より前に描く
use crate::{
    AnyElement, App, Bounds, ContentMask, Element, GlobalElementId, InspectorElementId,
    IntoElement, LayoutId, Pixels, RaisedDraws, Window,
};

/// 子を、囲み（`Window::collect_raised` の中）のほかの子より後に描く要素を作る。組み（layout）は今の木のまま。
/// 囲みの中でなければ、ふつうの子と同じく、その場で描く
pub fn raised(child: impl IntoElement) -> Raised {
    Raised {
        child: Some(child.into_any_element()),
    }
}

/// `raised` で作る要素
pub struct Raised {
    child: Option<AnyElement>,
}

impl Element for Raised {
    type RequestLayoutState = ();
    /// 囲みの外で、その場で描くときの子
    type PrepaintState = Option<AnyElement>;

    fn id(&self) -> Option<crate::ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let layout_id = self.child.as_mut().unwrap().request_layout(window, cx);
        (layout_id, ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<AnyElement> {
        let child = self.child.take().unwrap();
        match window.raise_draw(child) {
            Ok(()) => None,
            Err(mut child) => {
                child.prepaint(window, cx);
                Some(child)
            }
        }
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        here: &mut Option<AnyElement>,
        window: &mut Window,
        cx: &mut App,
    ) {
        if let Some(child) = here {
            child.paint(window, cx);
        }
    }
}

impl IntoElement for Raised {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}

/// 囲みを作る要素。子の木の中の `raised` の要素を、子を描いた後に、この要素の四角の中で描く
/// （`List` は自分で囲みになる。それ以外の所で囲みが要るときに使う）
pub fn raised_scope(child: impl IntoElement) -> RaisedScope {
    RaisedScope {
        child: child.into_any_element(),
    }
}

/// `raised_scope` で作る要素
pub struct RaisedScope {
    child: AnyElement,
}

impl Element for RaisedScope {
    type RequestLayoutState = ();
    type PrepaintState = RaisedDraws;

    fn id(&self) -> Option<crate::ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        (self.child.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> RaisedDraws {
        let (_, mut raised) = window.collect_raised(|window| self.child.prepaint(window, cx));
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            window.prepaint_raised(&mut raised, cx)
        });
        raised
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        raised: &mut RaisedDraws,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.child.paint(window, cx);
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            window.paint_raised(raised, cx)
        });
    }
}

impl IntoElement for RaisedScope {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}
