use std::borrow::Cow;

use iced::{
    widget::{text, Column, Row, Space},
    Element, Length,
};

use super::{
    anchored_menu, context_menu_button, context_menu_item, main_menu_panel, menu_item, menu_panel,
    menu_row_len,
};
use crate::{
    domain::catalog::ProviderId,
    presentation::{
        i18n::Direction,
        icons,
        model::{
            interaction::{ContextMenuFocus, ContextMenuState, CtxAction, SubmenuKind},
            Message, MusicPlayer,
        },
        theme,
        theme::AppTheme,
        ui::{ids::CONTEXT_MENU_ROW_ID, styles::icon_style_fg_muted},
    },
};

#[allow(clippy::too_many_lines)]
pub(crate) fn view_context_menu<'a>(
    player: &'a MusicPlayer,
    menu: &'a ContextMenuState,
) -> Element<'a, Message, AppTheme> {
    let pos_x = menu.anchor.position.0;
    let n = menu.target_indices.len();
    let row_len = menu_row_len(player);

    let actions = menu.actions(&player.stream_cache);
    let items = actions.iter().enumerate().map(|(i, action)| {
        let liked = player.is_track_liked(&menu.track);
        let (label, icon) = action_label(*action, n, player.strings, liked);
        let focused = menu.anchor.hovered == Some(ContextMenuFocus::Item(i));
        let chevron = action.submenu().is_some();
        menu_item(
            player.strings.direction,
            label,
            icon,
            i,
            focused,
            chevron,
            action.to_message(menu),
            row_len,
        )
    });

    let mut row_children: Vec<Element<'_, Message, AppTheme>> =
        vec![main_menu_panel(player, items)];
    let mut anchor_x = pos_x;
    if let Some(kind) = menu.open_submenu_kind(&player.stream_cache) {
        let mut entries =
            submenu_entries(kind, menu, &player.stream_cache, row_len, player.strings).peekable();
        // Skip until the capture task has delivered geometry, so the submenu
        // doesn't render at the panel top and jump once bounds arrive.
        let geo = player
            .bounds
            .context_menu
            .as_ref()
            .filter(|_| entries.peek().is_some());
        if let Some(geo) = geo {
            let parent_index = match menu.anchor.hovered {
                Some(ContextMenuFocus::Item(i)) => i,
                Some(ContextMenuFocus::Sub(..)) => actions
                    .iter()
                    .position(|a| a.submenu() == Some(kind))
                    .unwrap_or(0),
                None => 0,
            };

            let offset = geo.row_offsets.get(parent_index).copied().unwrap_or(0.0);
            // A submenu opens towards the reading end: right normally, left in
            // a right-to-left locale, flipping when that side runs out of room.
            let submenu_left = match player.strings.direction {
                Direction::Ltr => {
                    pos_x + 2.0 * geo.panel.width + theme::SPACING_XS > player.window_size.width
                }
                Direction::Rtl => pos_x >= geo.panel.width + theme::SPACING_XS,
            };
            let submenu: Element<'_, Message, AppTheme> = Column::with_children([
                Space::new().height(offset).into(),
                menu_panel(player, entries).into(),
            ])
            .into();
            let spacer: Element<'_, Message, AppTheme> =
                Space::new().width(theme::SPACING_XS).into();
            if submenu_left {
                // Keep the main panel anchored at `pos_x`; open the submenu
                // to its left instead of pushing the panel right.
                anchor_x -= geo.panel.width + theme::SPACING_XS;
                row_children.insert(0, submenu);
                row_children.insert(1, spacer);
            } else {
                row_children.push(spacer);
                row_children.push(submenu);
            }
        }
    }

    let mut anchor = menu.anchor.clone();
    anchor.position = (anchor_x, menu.anchor.position.1);
    anchored_menu(&anchor, Row::with_children(row_children).into())
}
fn action_label(
    action: CtxAction,
    n: usize,
    tr: &crate::presentation::i18n::Strings,
    liked: bool,
) -> (Cow<'_, str>, &'static [u8]) {
    match action {
        CtxAction::Play => (Cow::Borrowed(tr.ctx_play), icons::PLAY_ICON),
        CtxAction::Like => (
            Cow::Borrowed(if liked { tr.ctx_unlike } else { tr.ctx_like }),
            icons::HEART_ICON,
        ),
        CtxAction::Edit => (Cow::Borrowed(tr.ctx_edit), icons::EDIT_ICON),
        CtxAction::GoToArtist => (Cow::Borrowed(tr.ctx_go_to_artist), icons::ARTIST_ICON),
        CtxAction::AddToQueue => (
            if n > 1 {
                Cow::Owned((tr.ctx_add_to_queue_n)(n))
            } else {
                Cow::Borrowed(tr.ctx_add_to_queue)
            },
            icons::QUEUE_ICON,
        ),
        CtxAction::AddToPlaylist => (
            if n > 1 {
                Cow::Owned((tr.ctx_add_to_playlist_n)(n))
            } else {
                Cow::Borrowed(tr.ctx_add_to_playlist)
            },
            icons::FOLDER_ICON,
        ),
        CtxAction::Download => (
            if n > 1 {
                Cow::Owned((tr.ctx_download_n)(n))
            } else {
                Cow::Borrowed(tr.ctx_download)
            },
            icons::DOWNLOAD_ICON,
        ),
        CtxAction::SongRadio => (Cow::Borrowed(tr.song_radio), icons::RADIO_ICON),
        CtxAction::ArtistRadio => (Cow::Borrowed(tr.artist_radio), icons::RADIO_ICON),
        CtxAction::RemoveFromQueue => (
            if n > 1 {
                Cow::Owned((tr.ctx_remove_from_queue_n)(n))
            } else {
                Cow::Borrowed(tr.ctx_remove_from_queue)
            },
            icons::DELETE_ICON,
        ),
        CtxAction::RemoveFromPlaylist => (
            if n > 1 {
                Cow::Owned((tr.ctx_remove_from_playlist_n)(n))
            } else {
                Cow::Borrowed(tr.ctx_remove_from_playlist)
            },
            icons::DELETE_ICON,
        ),
        CtxAction::RemoveFromRecent => (
            if n > 1 {
                Cow::Owned((tr.ctx_remove_from_recent_n)(n))
            } else {
                Cow::Borrowed(tr.ctx_remove_from_recent)
            },
            icons::DELETE_ICON,
        ),
        CtxAction::AddToTrashbin => (
            if n > 1 {
                Cow::Owned((tr.ctx_add_to_trashbin_n)(n))
            } else {
                Cow::Borrowed(tr.ctx_add_to_trashbin)
            },
            icons::DELETE_ICON,
        ),
        CtxAction::RemoveFromTrashbin => (
            if n > 1 {
                Cow::Owned((tr.ctx_remove_from_trashbin_n)(n))
            } else {
                Cow::Borrowed(tr.ctx_remove_from_trashbin)
            },
            icons::DELETE_ICON,
        ),
        CtxAction::ClearCache => (Cow::Borrowed(tr.ctx_clear_cache), icons::CACHE_ICON),
        CtxAction::OpenInBrowser => (
            Cow::Borrowed(tr.ctx_open_in_browser),
            icons::EXTERNAL_LINK_ICON,
        ),
    }
}

/// A context-menu row; `chevron` marks a submenu parent (clicking it still
/// triggers the default action). Mouse hover feeds keyboard focus.
#[allow(clippy::too_many_lines)]
fn submenu_entries<'a>(
    kind: SubmenuKind,
    menu: &'a ContextMenuState,
    cache: &crate::infrastructure::data::cache::StreamCache,
    row_len: Length,
    tr: &'a crate::presentation::i18n::Strings,
) -> impl Iterator<Item = Element<'a, Message, AppTheme>> {
    menu.submenu_providers(kind, cache)
        .into_iter()
        .enumerate()
        .map(move |(i, provider)| {
            let focused = menu.anchor.hovered == Some(ContextMenuFocus::Sub(kind, i));
            // `(label builder, icon, whether the track carries an id here,
            // whether a missing id falls back to search)`.
            let (label_for, icon, has_id, search_fallback) = match kind {
                SubmenuKind::Play => (
                    tr.sub_play_via,
                    icons::PLAY_ICON,
                    if provider == ProviderId::Local {
                        menu.track.local_path().is_some()
                    } else {
                        menu.track.has_provider(provider)
                    },
                    true,
                ),
                SubmenuKind::Download => (
                    tr.sub_download_from,
                    icons::DOWNLOAD_ICON,
                    menu.track.has_provider(provider),
                    true,
                ),
                SubmenuKind::SongRadio | SubmenuKind::ArtistRadio => {
                    (tr.sub_via, icons::RADIO_ICON, true, false)
                }
                SubmenuKind::GoToArtist => (
                    tr.sub_on,
                    icons::ARTIST_ICON,
                    menu.track.provider_artist_id(provider).is_some(),
                    true,
                ),
                SubmenuKind::ClearCache => {
                    (tr.sub_clear_cache_from, icons::CACHE_ICON, true, false)
                }
            };
            let by_search = search_fallback && !has_id;
            let label = if provider == ProviderId::Local {
                Cow::Borrowed(tr.ctx_play_local)
            } else {
                Cow::Owned(label_for(&tr.provider(provider), by_search))
            };
            let icon = if by_search { icons::SEARCH_ICON } else { icon };
            let message = kind.entry_message(provider, menu);
            let item = context_menu_item(
                tr.direction,
                [
                    icons::icon(icon, theme::ICON_SIZE_MD)
                        .style(icon_style_fg_muted())
                        .into(),
                    tr.direction.leading(text(label)),
                ]
                .into_iter(),
                focused,
            );

            context_menu_button(
                item.id(CONTEXT_MENU_ROW_ID).width(row_len),
                message,
                ContextMenuFocus::Sub(kind, i),
            )
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{application::language::Language, presentation::i18n::StringsFor};

    #[test]
    fn like_label_flips_for_a_liked_track() {
        let strings = Language::En.strings();
        let (label, _) = action_label(CtxAction::Like, 1, strings, false);
        assert_eq!(label, strings.ctx_like);
        let (label, _) = action_label(CtxAction::Like, 1, strings, true);
        assert_eq!(label, strings.ctx_unlike);
    }
}
