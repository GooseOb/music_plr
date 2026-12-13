use iced::Task;

use crate::presentation::model::{message::Message, MusicPlayer};

impl MusicPlayer {
    pub(crate) fn publish_primary_selection(&mut self, text: String) -> Task<Message> {
        if text.is_empty() || self.last_primary_selection.as_deref() == Some(text.as_str()) {
            return Task::none();
        }
        self.last_primary_selection = Some(text.clone());
        iced::clipboard::write_primary(text)
    }

    pub(crate) fn publish_primary_from_editor(
        &mut self,
        selection: Option<String>,
    ) -> Task<Message> {
        selection.map_or_else(Task::none, |text| self.publish_primary_selection(text))
    }
}

#[cfg(test)]
mod tests {
    use crate::{infrastructure::data::config, presentation::model::MusicPlayer};

    #[test]
    fn primary_selection_is_published_once_per_change() {
        let mut player = MusicPlayer::new_with(config::Config::default());
        let _ = player.publish_primary_selection("chosen".into());
        let _ = player.publish_primary_selection("chosen".into());
        assert_eq!(player.last_primary_selection.as_deref(), Some("chosen"));

        let _ = player.publish_primary_selection("other".into());
        let _ = player.publish_primary_selection(String::new());
        assert_eq!(player.last_primary_selection.as_deref(), Some("other"));
    }
}
