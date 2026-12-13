//! Publishes text selected in an input to the Wayland PRIMARY selection.

use iced::{
    advanced::{
        layout, mouse, overlay, renderer, text,
        widget::tree::{self, Tree},
        Clipboard, Layout, Shell, Widget,
    },
    widget::{text_input, TextInput},
    Element, Event, Length, Rectangle, Size, Vector,
};

use crate::presentation::{model::Message, theme::AppTheme};

type Paragraph = <iced::Renderer as text::Renderer>::Paragraph;
type InputState = text_input::State<Paragraph>;

pub(crate) fn selectable_input<'a>(
    value: &str,
    input: TextInput<'a, Message, AppTheme>,
) -> Element<'a, Message, AppTheme> {
    SelectableInput {
        value: text_input::Value::new(value),
        input: input.into(),
    }
    .into()
}

struct SelectableInput<'a> {
    value: text_input::Value,
    input: Element<'a, Message, AppTheme>,
}

impl Widget<Message, AppTheme, iced::Renderer> for SelectableInput<'_> {
    fn size(&self) -> Size<Length> {
        self.input.as_widget().size()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &iced::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.input
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits)
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut iced::Renderer,
        theme: &AppTheme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        self.input.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            layout,
            cursor,
            viewport,
        );
    }

    fn tag(&self) -> tree::Tag {
        tree::Tag::stateless()
    }

    fn state(&self) -> tree::State {
        tree::State::None
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.input)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.input));
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &iced::Renderer,
        operation: &mut dyn iced::advanced::widget::Operation,
    ) {
        self.input
            .as_widget_mut()
            .operate(&mut tree.children[0], layout, renderer, operation);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        self.input.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );

        if !matches!(
            event,
            Event::Mouse(
                mouse::Event::CursorMoved { .. }
                    | mouse::Event::ButtonPressed(_)
                    | mouse::Event::ButtonReleased(_)
            ) | Event::Keyboard(_)
        ) {
            return;
        }

        let tree::State::Some(_) = &tree.children[0].state else {
            return;
        };
        let state = tree.children[0].state.downcast_ref::<InputState>();
        if let Some((start, end)) = state.cursor().selection(&self.value) {
            let selected = self.value.select(start, end).to_string();
            if !selected.is_empty() {
                shell.publish(Message::PrimarySelectionChanged(selected));
            }
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        self.input.as_widget().mouse_interaction(
            &tree.children[0],
            layout,
            cursor,
            viewport,
            renderer,
        )
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &iced::Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, AppTheme, iced::Renderer>> {
        self.input.as_widget_mut().overlay(
            &mut tree.children[0],
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}

impl<'a> From<SelectableInput<'a>> for Element<'a, Message, AppTheme> {
    fn from(widget: SelectableInput<'a>) -> Self {
        Element::new(widget)
    }
}
