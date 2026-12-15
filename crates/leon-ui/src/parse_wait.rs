//! Markdown that tells a transcript's list it is not parsed yet. The text
//! library parses a text over 4 KB off the UI thread, so its first layout is
//! nearly empty; a list keeps the height it measured, and a scroll up into
//! that answer then lands near its top instead of moving by the scroll.

use std::cell::Cell;

use gpui::{
    AnyElement, App, Bounds, Element, ElementId, Global, GlobalElementId, InspectorElementId,
    IntoElement as _, LayoutId, ListState, Pixels, SharedString, Window,
};
use gpui_component::text::{TextView, TextViewState};

/// Set when markdown is laid out before its text is parsed; read, and
/// cleared, by the list right after it lays out an item.
#[derive(Default)]
struct Unparsed(Cell<bool>);

impl Global for Unparsed {}

/// Makes `state` keep an item's height only once its markdown is parsed: until
/// then the item is laid out again each frame, its library state kept alive.
pub(crate) fn wait_for_parse(state: &ListState) {
    state.set_item_measurement_readiness(|_, cx| {
        !cx.try_global::<Unparsed>()
            .is_some_and(|unparsed| unparsed.0.replace(false))
    });
}

/// Before a list lays out an item: what other text set is not this item's.
pub(crate) fn start_item(cx: &App) {
    if let Some(unparsed) = cx.try_global::<Unparsed>() {
        unparsed.0.set(false);
    }
}

/// `text` drawn by `view`, from a library state this element keeps.
pub(crate) struct Markdown {
    pub(crate) id: ElementId,
    pub(crate) text: SharedString,
    pub(crate) view: fn(TextView) -> TextView,
}

impl Element for Markdown {
    type RequestLayoutState = AnyElement;
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, AnyElement) {
        let text = self.text.clone();
        let state = window.use_keyed_state("text", cx, |_, cx| TextViewState::markdown(&text, cx));
        state.update(cx, |state, cx| state.set_text(&self.text, cx));
        if !self.text.is_empty() && state.read(cx).rendered_text().source().is_empty() {
            cx.default_global::<Unparsed>().0.set(true);
        }
        let mut view = (self.view)(TextView::new(&state)).into_any_element();
        (view.request_layout(window, cx), view)
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        view: &mut AnyElement,
        window: &mut Window,
        cx: &mut App,
    ) {
        view.prepaint(window, cx);
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        view: &mut AnyElement,
        (): &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        view.paint(window, cx);
    }
}
