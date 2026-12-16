use iced::{
    alignment,
    widget::{slider, text, Column, Container},
    Element, Length,
};

use crate::{
    presentation::{
        icons,
        model::{Message, MusicPlayer, ViewKind},
        theme::{self, AppTheme},
        ui::{
            styles::{
                bg_tertiary, fg_secondary, icon_style_fg, icon_style_fg_muted,
                icon_style_fg_secondary,
            },
            widgets::{
                icon_button, play_pause_button, playbar_toggle_button, subtitle_artists, thumbnail,
                ProgressBar,
            },
        },
    },
    util::format_duration,
};

fn time_text(time: u32) -> Element<'static, Message, AppTheme> {
    text(format_duration(time))
        .size(theme::TEXT_SIZE_XS)
        .style(fg_secondary())
        .width(theme::TIME_TEXT_WIDTH)
        .center()
        .into()
}

#[allow(clippy::too_many_lines)]
pub(crate) fn view_playbar<'a>(player: &'a MusicPlayer) -> Element<'a, Message, AppTheme> {
    let dir = player.strings.direction;
    let track = player.session.queue.current();
    let title = track.map_or(player.strings.not_playing, |t| t.title.as_str());

    let track_thumb: Element<'a, Message, AppTheme> = if let Some(t) = track {
        let thumb = player.thumbnail_index.get(t.source, t.primary_id());

        thumbnail(theme::PLAYBAR_THUMBNAIL_SIZE, thumb)
    } else {
        icons::icon(icons::MUSIC_ICON, theme::PLAYBAR_THUMBNAIL_SIZE)
            .style(icon_style_fg_muted())
            .into()
    };

    let children = std::iter::once(text(title).into())
        .chain(track.and_then(|t| subtitle_artists(player.session.focused, t, dir)));

    let track_info = Column::with_children(children).spacing(theme::SPACING_XXS);

    let elapsed_text = time_text((player.playback_progress() * player.duration) as u32);
    let total_text = time_text(player.duration as u32);

    let (skip_back, skip_forward) =
        dir.mirrored_pair(icons::SKIP_BACK_ICON, icons::SKIP_FORWARD_ICON);
    let controls = Container::new(
        dir.row(
            [
                icon_button(skip_back, theme::ICON_SIZE_MD, icon_style_fg())
                    .padding(theme::SPACING_2XS)
                    .on_press(Message::PreviousTrack)
                    .into(),
                play_pause_button(player.is_playing, player.track_loading)
                    .padding(theme::SPACING_SM)
                    .on_press_maybe((!player.track_loading).then_some(Message::TogglePlayPause))
                    .into(),
                icon_button(skip_forward, theme::ICON_SIZE_MD, icon_style_fg())
                    .padding(theme::SPACING_2XS)
                    .on_press(Message::NextTrack)
                    .into(),
            ]
            .into_iter(),
        )
        .spacing(theme::SPACING_SM)
        .align_y(alignment::Vertical::Center),
    )
    .center_x(Length::Fill);

    let progress: Element<'_, Message, AppTheme> = ProgressBar::new(
        player.progress,
        player.progress_at,
        player.duration,
        player.is_playing && !player.track_loading,
    )
    .into();

    let controls_and_progress =
        Column::with_children([controls.into(), progress]).spacing(theme::SPACING_XS);

    let volume_slider = slider(0.0..=1.0, player.session.volume, Message::SetVolume)
        .width(theme::VOLUME_SLIDER_WIDTH)
        .step(0.01f32);

    let queue_btn = playbar_toggle_button(icons::QUEUE_ICON, player.session.show_queue)
        .on_press(Message::ToggleQueue);

    let repeat_btn = playbar_toggle_button(icons::REPEAT_ICON, player.session.repeat)
        .on_press(Message::ToggleRepeat);

    let liked = player.is_current_track_liked();
    let like_btn = track.map(|_| {
        playbar_toggle_button(icons::HEART_ICON, liked).on_press(Message::ToggleCurrentTrackLike)
    });

    let lyrics_open = matches!(player.focused_pane().view_data().kind, ViewKind::Lyrics(_));
    let lyrics_btn = playbar_toggle_button(icons::LYRICS_ICON, lyrics_open)
        .on_press(Message::ShowLyrics(player.session.focused));

    Container::new(
        dir.row(
            [
                Container::new(track_thumb)
                    .width(theme::PLAYBAR_THUMBNAIL_SIZE)
                    .height(theme::PLAYBAR_THUMBNAIL_SIZE)
                    .into(),
                Container::new(track_info)
                    .width(theme::PLAYBAR_TRACK_INFO_WIDTH)
                    .align_x(dir.align())
                    .into(),
                like_btn.into(),
                Container::new(elapsed_text).into(),
                Container::new(controls_and_progress)
                    .width(Length::Fill)
                    .into(),
                Container::new(total_text).into(),
                icons::icon(icons::VOLUME_ICON, theme::ICON_SIZE_SM)
                    .style(icon_style_fg_secondary())
                    .into(),
                volume_slider.into(),
                repeat_btn.into(),
                queue_btn.into(),
                lyrics_btn.into(),
            ]
            .into_iter(),
        )
        .spacing(theme::SPACING_MD)
        .align_y(alignment::Vertical::Center)
        .padding([theme::SPACING_LG, theme::SPACING_XL]),
    )
    .style(bg_tertiary())
    .into()
}
