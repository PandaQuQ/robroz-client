//! First line of a paused conversation: name, full status badge and time.
use iced::advanced::layout::{self, Layout};
use iced::advanced::mouse;
use iced::advanced::renderer;
use iced::advanced::widget::{tree, Operation, Tree, Widget};
use iced::{Element, Length, Point, Rectangle, Size};

#[derive(Clone, Copy)]
struct Selected {
    name: usize,
    badge: usize,
}

// Children: time, normal badge, compact badge, then name candidates from
// longest to shortest.
struct PausedRow<'a, M> {
    children: Vec<Element<'a, M>>,
    has_preview: bool,
}

pub(crate) fn paused_row<'a, M: 'a>(
    time: Element<'a, M>,
    badge: Element<'a, M>,
    compact_badge: Element<'a, M>,
    names: Vec<Element<'a, M>>,
    has_preview: bool,
) -> Element<'a, M> {
    let mut children = vec![time, badge, compact_badge];
    children.extend(names);
    Element::new(PausedRow {
        children,
        has_preview,
    })
}

impl<M> Widget<M, iced::Theme, iced::Renderer> for PausedRow<'_, M> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Selected>()
    }
    fn state(&self) -> tree::State {
        tree::State::new(Selected { name: 3, badge: 1 })
    }
    fn children(&self) -> Vec<Tree> {
        self.children.iter().map(Tree::new).collect()
    }
    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(&self.children);
    }
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Shrink)
    }
    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &iced::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let natural =
            layout::Limits::new(Size::ZERO, Size::new(f32::INFINITY, limits.max().height));
        let mut nodes: Vec<_> = (0..self.children.len())
            .map(|_| layout::Node::default())
            .collect();
        for i in 0..3 {
            nodes[i] =
                self.children[i]
                    .as_widget_mut()
                    .layout(&mut tree.children[i], renderer, &natural);
        }
        let width = limits.max().width;
        let time_w = nodes[0].size().width;
        let time_gap = |compact: bool| {
            if time_w == 0.0 {
                0.0
            } else if compact {
                3.0
            } else {
                6.0
            }
        };
        let required = |name_w: f32, compact: bool, nodes: &[layout::Node]| {
            let badge = if compact { 2 } else { 1 };
            name_w
                + if compact { 3.0 } else { 5.0 }
                + nodes[badge].size().width
                + time_gap(compact)
                + time_w
        };

        // Prefer the longest name, then preserve normal spacing when possible.
        let mut selected = Selected {
            name: self.children.len() - 1,
            badge: 2,
        };
        let mut compact = true;
        for i in 3..self.children.len() {
            nodes[i] =
                self.children[i]
                    .as_widget_mut()
                    .layout(&mut tree.children[i], renderer, &natural);
            let name_w = nodes[i].size().width;
            let normal_fits = required(name_w, false, &nodes) <= width;
            let compact_fits = required(name_w, true, &nodes) <= width;
            if normal_fits || compact_fits {
                compact = !normal_fits;
                selected = Selected {
                    name: i,
                    badge: if compact { 2 } else { 1 },
                };
                break;
            }
        }
        *tree.state.downcast_mut::<Selected>() = selected;

        let name = nodes[selected.name].size();
        let badge = nodes[selected.badge].size();
        let time = nodes[0].size();
        let name_height = name.height.max(badge.height);
        let height = name_height.max(time.height);
        let width = if width.is_finite() {
            width
        } else {
            required(name.width, compact, &nodes)
        };
        let (name_top, time_top) = if self.has_preview {
            (0.0, 0.0)
        } else {
            ((height - name_height) / 2.0, (height - time.height) / 2.0)
        };
        nodes[0].move_to_mut(Point::new((width - time.width).max(0.0), time_top));
        nodes[selected.name].move_to_mut(Point::new(
            0.0,
            name_top + (name_height - name.height) / 2.0,
        ));
        nodes[selected.badge].move_to_mut(Point::new(
            name.width + if compact { 3.0 } else { 5.0 },
            name_top + (name_height - badge.height) / 2.0,
        ));
        layout::Node::with_children(Size::new(width, height), nodes)
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &iced::Renderer,
        operation: &mut dyn Operation,
    ) {
        let selected = *tree.state.downcast_ref::<Selected>();
        operation.traverse(&mut |operation| {
            for i in [selected.name, selected.badge, 0] {
                self.children[i].as_widget_mut().operate(
                    &mut tree.children[i],
                    layout.child(i),
                    renderer,
                    operation,
                );
            }
        });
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
        let selected = *tree.state.downcast_ref::<Selected>();
        for i in [selected.name, selected.badge, 0] {
            self.children[i].as_widget().draw(
                &tree.children[i],
                renderer,
                theme,
                style,
                layout.child(i),
                cursor,
                viewport,
            );
        }
    }
}
