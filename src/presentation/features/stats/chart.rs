use iced::{
    advanced::{
        graphics::geometry::Renderer as _,
        layout, mouse, renderer,
        widget::{tree, Tree},
        Clipboard, Layout, Shell, Widget,
    },
    widget::canvas,
    Element, Event, Length, Point, Rectangle, Size, Vector,
};
use iced_core::Renderer as _;

use crate::presentation::{
    model::{pane::PaneId, Message, StatsAction},
    theme::{self, AppTheme},
};

const CHART_HEIGHT: f32 = 170.0;
const LABEL_SPACE: f32 = 14.0;

pub struct StatsChart {
    pane: PaneId,
    values: Vec<f32>,
    max: f32,
    hovered: Option<usize>,
    selected: Option<usize>,
}

#[derive(Default)]
struct State {
    last_hover: Option<usize>,
}

impl StatsChart {
    pub fn new(
        pane: PaneId,
        values: Vec<f32>,
        max: f32,
        hovered: Option<usize>,
        selected: Option<usize>,
    ) -> Self {
        Self {
            pane,
            values,
            max: max.max(1.0),
            hovered,
            selected,
        }
    }

    fn index_at(x: f32, bounds: Rectangle, count: usize) -> Option<usize> {
        if count == 0 || x < bounds.x || x >= bounds.x + bounds.width {
            return None;
        }
        let slot = bounds.width / count as f32;
        let index = ((x - bounds.x) / slot).floor() as usize;
        (index < count).then_some(index)
    }
}

impl Widget<Message, AppTheme, iced::Renderer> for StatsChart {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fixed(CHART_HEIGHT))
    }

    fn layout(
        &mut self,
        _tree: &mut Tree,
        _renderer: &iced::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        layout::Node::new(limits.resolve(Length::Fill, Length::Fixed(CHART_HEIGHT), Size::ZERO))
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &iced::Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        _viewport: &Rectangle,
    ) {
        if let Event::Mouse(mouse::Event::CursorMoved { .. }) = event {
            let state: &mut State = tree.state.downcast_mut();
            let index = cursor
                .position_over(layout.bounds())
                .and_then(|point| Self::index_at(point.x, layout.bounds(), self.values.len()));
            if state.last_hover != index {
                state.last_hover = index;
                shell.publish(Message::StatsAction(self.pane, StatsAction::Hover(index)));
            }
        } else if let Event::Mouse(mouse::Event::CursorLeft) = event {
            let state: &mut State = tree.state.downcast_mut();
            if state.last_hover.is_some() {
                state.last_hover = None;
                shell.publish(Message::StatsAction(self.pane, StatsAction::Hover(None)));
            }
        } else if let Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) = event {
            let index = cursor
                .position_over(layout.bounds())
                .and_then(|point| Self::index_at(point.x, layout.bounds(), self.values.len()));
            if let Some(index) = index {
                shell.publish(Message::StatsAction(
                    self.pane,
                    StatsAction::ClickBucket(index),
                ));
                shell.capture_event();
            }
        }
    }

    fn mouse_interaction(
        &self,
        _tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        if cursor.is_over(layout.bounds()) && !self.values.is_empty() {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::default()
        }
    }

    fn draw(
        &self,
        _tree: &Tree,
        renderer: &mut iced::Renderer,
        theme: &AppTheme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        if bounds.width < 1.0 || bounds.height < 1.0 || self.values.is_empty() {
            return;
        }
        let palette = &theme.palette;
        let slot = bounds.width / self.values.len() as f32;
        let bar_width = (slot * 0.72).max(1.0);
        let baseline = bounds.height - LABEL_SPACE;
        let mut frame = canvas::Frame::new(renderer, bounds.size());

        for (index, value) in self.values.iter().enumerate() {
            let ratio = (*value / self.max).clamp(0.0, 1.0);
            let height = (ratio * baseline).max(1.0);
            let x = slot * index as f32 + (slot - bar_width) / 2.0;
            let color = if self.selected == Some(index) {
                palette.fg_accent
            } else if self.hovered == Some(index) {
                palette.accent_hover
            } else {
                theme::blend_colors(palette.bg_tertiary, palette.accent, 0.25 + ratio * 0.75)
            };
            frame.fill(
                &canvas::Path::rectangle(
                    Point::new(x, baseline - height),
                    Size::new(bar_width, height),
                ),
                color,
            );
            if self.selected == Some(index) {
                frame.fill(
                    &canvas::Path::rectangle(
                        Point::new(x, baseline + 1.0),
                        Size::new(bar_width, 2.0),
                    ),
                    palette.fg_accent,
                );
            }
        }
        frame.fill(
            &canvas::Path::rectangle(Point::new(0.0, baseline), Size::new(bounds.width, 1.0)),
            palette.fg_muted,
        );

        let geometry = frame.into_geometry();
        renderer.with_translation(Vector::new(bounds.x, bounds.y), |renderer| {
            renderer.draw_geometry(geometry);
        });
    }
}

impl From<StatsChart> for Element<'_, Message, AppTheme> {
    fn from(chart: StatsChart) -> Self {
        Element::new(chart)
    }
}
