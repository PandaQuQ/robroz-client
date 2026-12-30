//! Lightweight iced `Widget` wrapper that reports the screen-space bounds of
//! every tracked `text_input` to the `wasm32` DOM IME bridge.
//!
//! On native targets, `ime_tracker` is a zero-cost pass-through.

use iced::Element;

#[cfg(target_arch = "wasm32")]
use iced::advanced::layout::{self, Layout};
#[cfg(target_arch = "wasm32")]
use iced::advanced::mouse;
#[cfg(target_arch = "wasm32")]
use iced::advanced::overlay;
#[cfg(target_arch = "wasm32")]
use iced::advanced::renderer;
#[cfg(target_arch = "wasm32")]
use iced::advanced::widget::operation::{Focusable, Operation};
#[cfg(target_arch = "wasm32")]
use iced::advanced::widget::{Id, Tree, Widget};
#[cfg(target_arch = "wasm32")]
use iced::advanced::{Clipboard, Shell};
#[cfg(target_arch = "wasm32")]
use iced::{window, Event, Length, Rectangle, Size};

#[cfg(target_arch = "wasm32")]
use crate::ime;
#[cfg(target_arch = "wasm32")]
use crate::ime_state::{FieldKind, Rect};

/// Wrap the root view so `wasm32` keeps the DOM IME bridge synchronized with
/// the exact bounds of every visible `text_input`.
pub fn ime_tracker<'a, M: 'a>(child: Element<'a, M>) -> Element<'a, M> {
    #[cfg(target_arch = "wasm32")]
    {
        Element::new(ImeTracker { child })
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        child
    }
}

#[cfg(target_arch = "wasm32")]
struct ImeTracker<'a, M> {
    child: Element<'a, M>,
}

#[cfg(target_arch = "wasm32")]
struct CollectInputs {
    found: Vec<(FieldKind, Rect, bool)>,
}

#[cfg(target_arch = "wasm32")]
impl CollectInputs {
    fn new() -> Self {
        Self { found: Vec::new() }
    }
}

#[cfg(target_arch = "wasm32")]
impl Operation<()> for CollectInputs {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<()>)) {
        operate(self);
    }

    fn focusable(&mut self, id: Option<&Id>, bounds: Rectangle, state: &mut dyn Focusable) {
        let Some(id) = id else {
            return;
        };
        for field in [
            FieldKind::Host,
            FieldKind::Token,
            FieldKind::Search,
            FieldKind::Composer,
        ] {
            if *id == Id::from(field.widget_id()) {
                self.found.push((
                    field,
                    Rect::new(bounds.x, bounds.y, bounds.width, bounds.height),
                    state.is_focused(),
                ));
                break;
            }
        }
    }
}

#[cfg(target_arch = "wasm32")]
impl<M> Widget<M, iced::Theme, iced::Renderer> for ImeTracker<'_, M> {
    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.child)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.child));
    }

    fn size(&self) -> Size<Length> {
        self.child.as_widget().size()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &iced::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let node = self
            .child
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits);
        let layout = Layout::new(&node);
        let mut op = CollectInputs::new();
        self.child
            .as_widget_mut()
            .operate(&mut tree.children[0], layout, renderer, &mut op);
        ime::update_layout_bounds(&op.found);
        node
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        viewport: &Rectangle,
    ) {
        self.child.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );

        let should_collect = matches!(
            event,
            Event::Window(window::Event::RedrawRequested(_))
                | Event::Window(window::Event::Resized(_))
                | Event::Mouse(mouse::Event::ButtonPressed(_))
                | Event::Touch(iced::touch::Event::FingerPressed { .. })
        );
        if should_collect {
            let mut op = CollectInputs::new();
            self.child
                .as_widget_mut()
                .operate(&mut tree.children[0], layout, renderer, &mut op);
            ime::update_layout_bounds(&op.found);
        }
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &iced::Renderer,
        operation: &mut dyn Operation,
    ) {
        self.child
            .as_widget_mut()
            .operate(&mut tree.children[0], layout, renderer, operation);
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        self.child.as_widget().mouse_interaction(
            &tree.children[0],
            layout,
            cursor,
            viewport,
            renderer,
        )
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut iced::Renderer,
        theme: &iced::Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        self.child.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            layout,
            cursor,
            viewport,
        );
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &iced::Renderer,
        viewport: &Rectangle,
        translation: iced::Vector,
    ) -> Option<overlay::Element<'b, M, iced::Theme, iced::Renderer>> {
        self.child.as_widget_mut().overlay(
            &mut tree.children[0],
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}
