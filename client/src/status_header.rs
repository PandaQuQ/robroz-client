//! Status-card title row whose height contains both the title and its action buttons.
use iced::advanced::layout::{self, Layout};
use iced::advanced::overlay;
use iced::advanced::renderer;
use iced::advanced::widget::{tree, Operation, Tree, Widget};
use iced::advanced::{mouse, Clipboard, Shell};
use iced::{Element, Event, Length, Point, Rectangle, Size, Vector};

struct HeaderRow<'a, M> {
    content: Element<'a, M>,
}

pub(crate) fn fit<'a, M: 'a>(content: Element<'a, M>) -> Element<'a, M> {
    Element::new(HeaderRow { content })
}

impl<M> Widget<M, iced::Theme, iced::Renderer> for HeaderRow<'_, M> {
    fn tag(&self) -> tree::Tag {
        self.content.as_widget().tag()
    }

    fn state(&self) -> tree::State {
        self.content.as_widget().state()
    }

    fn children(&self) -> Vec<Tree> {
        self.content.as_widget().children()
    }

    fn diff(&self, tree: &mut Tree) {
        self.content.as_widget().diff(tree);
    }

    fn size(&self) -> Size<Length> {
        Size::new(self.content.as_widget().size().width, Length::Shrink)
    }

    fn size_hint(&self) -> Size<Length> {
        Size::new(self.content.as_widget().size_hint().width, Length::Shrink)
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &iced::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        // Measure the title and every action at their natural heights, even
        // when the surrounding feed gives the card limited remaining space.
        let natural = layout::Limits::with_compression(
            Size::new(limits.min().width, 0.0),
            Size::new(limits.max().width, f32::INFINITY),
            Size::new(limits.compression().width, true),
        );
        let row = self
            .content
            .as_widget_mut()
            .layout(tree, renderer, &natural);

        let mut top = 0.0_f32;
        let mut bottom = row.size().height;
        for child in row.children() {
            let b = child.bounds();
            top = top.min(b.y);
            bottom = bottom.max(b.y + b.height);
        }

        // Round up so a fractional button edge, including its bottom border,
        // stays inside the title row in every skin.
        let shift = -top;
        let height = (bottom - top).ceil().max(limits.min().height);
        let inner = row.size();
        let offset = shift + ((height - (bottom - top)) / 2.0).max(0.0);
        layout::Node::with_children(
            Size::new(inner.width, height),
            vec![row.move_to(Point::new(0.0, offset))],
        )
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &iced::Renderer,
        operation: &mut dyn Operation,
    ) {
        let inner = layout.children().next().expect("header row layout");
        operation.container(None, layout.bounds());
        operation.traverse(&mut |operation| {
            self.content
                .as_widget_mut()
                .operate(tree, inner, renderer, operation);
        });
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
        let layout = layout.children().next().expect("header row layout");
        self.content.as_widget_mut().update(
            tree, event, layout, cursor, renderer, clipboard, shell, viewport,
        );
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        let layout = layout.children().next().expect("header row layout");
        self.content
            .as_widget()
            .mouse_interaction(tree, layout, cursor, viewport, renderer)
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
        let layout = layout.children().next().expect("header row layout");
        self.content
            .as_widget()
            .draw(tree, renderer, theme, style, layout, cursor, viewport);
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &iced::Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, M, iced::Theme, iced::Renderer>> {
        let layout = layout.children().next().expect("header row layout");
        self.content
            .as_widget_mut()
            .overlay(tree, layout, renderer, viewport, translation)
    }
}
