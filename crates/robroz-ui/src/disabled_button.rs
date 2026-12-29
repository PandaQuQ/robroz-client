//! Shared cursor and accessibility metadata for stale draft actions.

use iced::advanced::layout::{self, Layout};
use iced::advanced::overlay;
use iced::advanced::renderer;
use iced::advanced::widget::{tree, Operation, Tree, Widget};
use iced::advanced::{mouse, Clipboard, Shell};
use iced::{Element, Event, Length, Rectangle, Size, Vector};

use crate::i18n::Key;

/// Semantic information attached to a disabled action.
///
/// iced 0.14 exposes widget metadata through operations but has no built-in
/// bridge from these operations to operating-system screen readers.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DisabledButtonAccessibility {
    pub label: String,
    pub description: String,
    pub disabled: bool,
}

impl DisabledButtonAccessibility {
    pub fn new(label: &str) -> Self {
        let description = Key::DraftCardUnavailable.as_str().to_string();
        Self {
            label: format!("{label}, {description}"),
            description,
            disabled: true,
        }
    }
}

struct Unavailable<'a, M> {
    content: Element<'a, M>,
    info: DisabledButtonAccessibility,
}

pub(crate) fn unavailable<'a, M: 'a>(content: Element<'a, M>, label: &str) -> Element<'a, M> {
    Element::new(Unavailable {
        content,
        info: DisabledButtonAccessibility::new(label),
    })
}

impl<M> Widget<M, iced::Theme, iced::Renderer> for Unavailable<'_, M> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<DisabledButtonAccessibility>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(self.info.clone())
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        *tree.state.downcast_mut::<DisabledButtonAccessibility>() = self.info.clone();
        tree.children[0].diff(&self.content);
    }

    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn size_hint(&self) -> Size<Length> {
        self.content.as_widget().size_hint()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &iced::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.content
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits)
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        _renderer: &iced::Renderer,
        operation: &mut dyn Operation,
    ) {
        let info = tree.state.downcast_mut::<DisabledButtonAccessibility>();
        *info = self.info.clone();
        operation.text(None, layout.bounds(), &info.label);
        operation.custom(None, layout.bounds(), info);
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
        self.content.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
    }

    fn mouse_interaction(
        &self,
        _tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        _renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        match layout.bounds().intersection(viewport) {
            Some(visible) if cursor.is_over(visible) => mouse::Interaction::NotAllowed,
            _ => mouse::Interaction::None,
        }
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
        self.content.as_widget().draw(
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
        translation: Vector,
    ) -> Option<overlay::Element<'b, M, iced::Theme, iced::Renderer>> {
        self.content.as_widget_mut().overlay(
            &mut tree.children[0],
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::{scoped, Locale};

    #[test]
    fn unavailable_labels_are_localized() {
        for (locale, edit, send, unavailable) in [
            (Locale::Zh, "编辑", "确认发送", "不可用"),
            (Locale::En, "Edit", "Confirm send", "unavailable"),
        ] {
            let _guard = scoped(locale);
            for key in [Key::DraftCardEdit, Key::DraftCardConfirmSend] {
                let expected = if key == Key::DraftCardEdit {
                    edit
                } else {
                    send
                };
                let info = DisabledButtonAccessibility::new(key.as_str());
                assert_eq!(info.label, format!("{expected}, {unavailable}"));
                assert_eq!(info.description, unavailable);
                assert!(info.disabled);
            }
        }
    }
}
