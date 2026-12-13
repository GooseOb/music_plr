//! Localized labels for Home rows.

use crate::{
    domain::catalog::{HomeSection, HomeSectionKind, ProviderId},
    presentation::i18n::Strings,
};

/// The localized row title used when the provider supplies none.
pub fn default_title(kind: HomeSectionKind, tr: &'static Strings) -> &'static str {
    match kind {
        HomeSectionKind::QuickPicks => tr.quick_picks,
        HomeSectionKind::NewReleases => tr.new_releases,
        HomeSectionKind::Trending => tr.trending_now,
        HomeSectionKind::TopArtists => tr.top_artists,
        HomeSectionKind::ForYou => tr.for_you,
        HomeSectionKind::RecentlyAdded => tr.recently_added,
        HomeSectionKind::RecentlyPlayed => tr.recently_played,
        HomeSectionKind::MostPlayed => tr.most_played,
        HomeSectionKind::Starred => tr.starred,
        HomeSectionKind::Discover => tr.discover,
        HomeSectionKind::Artists => tr.artists,
    }
}

/// The title to draw: the provider's own shelf title when supplied, else the
/// localized kind title.
pub fn display_title(section: &HomeSection, tr: &'static Strings) -> String {
    let title = section.title.trim();
    if title.is_empty() {
        default_title(section.key.kind, tr).to_string()
    } else {
        title.to_string()
    }
}

/// A row label with its source appended, for a row that renders outside its
/// provider's block (the pane's quick picks).
pub fn titled(tr: &'static Strings, label: &str, provider: ProviderId) -> String {
    format!("{} · {}", label, tr.provider(provider))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        application::language::Language, domain::catalog::HomeSectionKey,
        presentation::i18n::StringsFor,
    };

    fn section(provider: ProviderId, kind: HomeSectionKind, title: &str) -> HomeSection {
        HomeSection::new(
            HomeSectionKey::new(provider, kind),
            title.to_string(),
            crate::domain::catalog::HomeSectionData::Tracks(Vec::new()),
        )
    }

    #[test]
    fn row_labels_keep_the_providers_own_title() {
        let strings = Language::En.strings();
        assert_eq!(
            display_title(
                &section(
                    ProviderId::YouTube,
                    HomeSectionKind::Trending,
                    "Trending songs for you"
                ),
                strings,
            ),
            "Trending songs for you"
        );
        assert_eq!(
            display_title(
                &section(ProviderId::Bandcamp, HomeSectionKind::NewReleases, " "),
                strings
            ),
            strings.new_releases
        );
    }

    #[test]
    fn quick_picks_label_names_its_provider() {
        let strings = Language::En.strings();
        assert_eq!(
            titled(strings, strings.quick_picks, ProviderId::YouTube),
            "Quick picks · YouTube"
        );
    }
}
