//! iced subscriptions: the tick, raw events, drag tracking and window handle.

use std::time::Duration;

use iced::Subscription;

use crate::presentation::model::{dialog::Dialog, message::Message, MusicPlayer};

impl MusicPlayer {
    pub fn subscription(&self) -> Subscription<Message> {
        Subscription::batch([
            self.tick_subscription(),
            Self::slow_event_subscription(),
            self.drag_subscription(),
            self.key_subscription(),
            Self::media_hwnd_subscription(),
        ])
    }

    /// The progress bar animates from the wall clock at draw time, so 1Hz
    /// suffices for everything the tick does: time texts, drift correction,
    /// and end-of-track detection (auto-advance can lag up to a second).
    /// A source starting is pushed from the audio thread, so the loader
    /// clears immediately.
    #[allow(clippy::unused_self)]
    fn tick_subscription(&self) -> Subscription<Message> {
        iced::time::every(Duration::from_secs(1)).map(|_| Message::Tick)
    }

    /// Discrete events only: mouse release and window. Keyboard lives in
    /// [`Self::key_subscription`], gated by open dialog.
    fn slow_event_subscription() -> Subscription<Message> {
        iced::event::listen_with(Self::slow_event_to_message)
    }

    /// Key chords decoded to [`Shortcut`](crate::presentation::model::Shortcut) at the event
    /// level. The context menu and the palette use their own matchers while
    /// open, so the main table stays off.
    fn key_subscription(&self) -> Subscription<Message> {
        use crate::presentation::model::shortcut;
        match &self.dialog {
            Some(Dialog::ContextMenu(_)) => iced::event::listen_with(shortcut::match_menu),
            Some(Dialog::Palette(_)) => iced::event::listen_with(shortcut::match_palette),
            _ => iced::event::listen_with(shortcut::match_main),
        }
    }

    fn drag_subscription(&self) -> Subscription<Message> {
        if self.drag.pressed.is_some() {
            iced::event::listen_with(Self::drag_event_to_message)
        } else {
            Subscription::none()
        }
    }

    /// Emits `Message::WindowOpened` once the application window is created, so
    /// the Windows HWND can be resolved for SMTC. A no-op subscription on the
    /// other platforms (media controls start without a window handle there).
    fn media_hwnd_subscription() -> Subscription<Message> {
        #[cfg(target_os = "windows")]
        {
            iced::window::open_events().map(Message::WindowOpened)
        }
        #[cfg(not(target_os = "windows"))]
        {
            Subscription::none()
        }
    }

    // `iced::event::listen_with` hands the event over by value, so the
    // by-value parameter is mandated by the API.
    #[allow(clippy::needless_pass_by_value)]
    fn slow_event_to_message(
        event: iced::Event,
        _status: iced::event::Status,
        _window: iced::window::Id,
    ) -> Option<Message> {
        match event {
            iced::Event::Mouse(iced::mouse::Event::ButtonReleased(iced::mouse::Button::Left)) => {
                Some(Message::LeftButtonReleased)
            }
            iced::Event::Window(iced::window::Event::CloseRequested) => Some(Message::WindowClose),
            iced::Event::Window(iced::window::Event::Resized(size)) => {
                Some(Message::WindowResized(size))
            }
            _ => None,
        }
    }

    // Cursor tracking runs only while a press is down (see
    // `drag_subscription`). Every message out of here means drag work, so the
    // handler applies it without re-checking whether tracking is wanted.
    #[allow(clippy::needless_pass_by_value)]
    fn drag_event_to_message(
        event: iced::Event,
        _status: iced::event::Status,
        _window: iced::window::Id,
    ) -> Option<Message> {
        match event {
            iced::Event::Mouse(iced::mouse::Event::CursorMoved { position }) => {
                Some(Message::CursorMoved(position))
            }
            _ => None,
        }
    }
}
