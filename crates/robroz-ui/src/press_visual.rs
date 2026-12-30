//! Normal, hover and pressed visuals for skins with separate primary colours.
use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer;
use iced::advanced::widget::{tree, Operation, Tree, Widget};
use iced::advanced::{mouse, Clipboard, Shell};
use iced::{Element, Event, Length, Rectangle, Size};

struct PressVisual<'a, M> {
    states: [Element<'a, M>; 3],
}

pub(crate) fn press_visual<'a, M: 'a>(
    normal: Element<'a, M>,
    hover: Element<'a, M>,
    pressed: Element<'a, M>,
) -> Element<'a, M> {
    Element::new(PressVisual {
        states: [normal, hover, pressed],
    })
}

impl<M> Widget<M, iced::Theme, iced::Renderer> for PressVisual<'_, M> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<bool>()
    }
    fn state(&self) -> tree::State {
        tree::State::new(false)
    }
    fn children(&self) -> Vec<Tree> {
        self.states.iter().map(Tree::new).collect()
    }
    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(&self.states.iter().collect::<Vec<_>>());
    }
    fn size(&self) -> Size<Length> {
        self.states[0].as_widget().size()
    }
    fn size_hint(&self) -> Size<Length> {
        self.states[0].as_widget().size_hint()
    }
    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &iced::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let base = self.states[0]
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits);
        let size = base.size();
        let mut children = vec![base];
        for i in 1..3 {
            children.push(self.states[i].as_widget_mut().layout(
                &mut tree.children[i],
                renderer,
                &layout::Limits::new(Size::ZERO, size),
            ));
        }
        layout::Node::with_children(size, children)
    }
    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &iced::Renderer,
        operation: &mut dyn Operation,
    ) {
        self.states[0].as_widget_mut().operate(
            &mut tree.children[0],
            layout.children().next().unwrap(),
            renderer,
            operation,
        );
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
        let pressed = tree.state.downcast_mut::<bool>();
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
            | Event::Touch(iced::touch::Event::FingerPressed { .. }) => {
                *pressed = cursor.is_over(layout.bounds());
                shell.request_redraw();
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
            | Event::Touch(iced::touch::Event::FingerLifted { .. })
            | Event::Touch(iced::touch::Event::FingerLost { .. })
                if *pressed =>
            {
                *pressed = false;
                shell.request_redraw();
            }
            _ => {}
        }
        self.states[0].as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout.children().next().unwrap(),
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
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
        let over = cursor.is_over(layout.bounds());
        let i = if over && *tree.state.downcast_ref::<bool>() {
            2
        } else if over {
            1
        } else {
            0
        };
        self.states[i].as_widget().draw(
            &tree.children[i],
            renderer,
            theme,
            style,
            layout.children().nth(i).unwrap(),
            cursor,
            viewport,
        );
    }
}
