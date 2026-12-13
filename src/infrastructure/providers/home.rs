//! Home-feed sections: per-provider discovery rows for the Home view.
//!
//! Every provider contributes a small, independently-failing list of rows.
//! `fetch_home` runs one provider at a time (the caller spawns a thread per
//! provider), so a slow or broken source never blocks the local rows.
use anyhow::Result;

use super::{CustomProviderKind, ProviderId};
pub use crate::domain::catalog::{HomeSection, HomeSectionData, HomeSectionKey, HomeSectionKind};
use crate::infrastructure::providers;

/// Seed every image this row shows into the thumbnail cache.
pub fn seed_thumbnails(
    data: &HomeSectionData,
    index: &mut crate::infrastructure::data::thumbnails::ThumbnailIndex,
) {
    match data {
        HomeSectionData::Tracks(tracks) => {
            for track in tracks {
                if !track.thumbnail().is_empty() {
                    index.ensure(track.source, track.primary_id(), track.thumbnail());
                }
            }
        }
        HomeSectionData::Cards(cards) => {
            for card in cards {
                index.ensure(card.card.provider, &card.card.id, &card.card.thumbnail);
            }
        }
    }
}

/// Providers that contribute home rows, in display order: the user's own
/// servers first (their library is what they came for), then the configured
/// default provider, then the remaining discovery sources.
pub fn home_providers(default: ProviderId) -> Vec<ProviderId> {
    let enabled: Vec<ProviderId> = providers::all()
        .into_iter()
        .filter(|provider| providers::capabilities(*provider).home)
        .collect();
    let mut providers: Vec<ProviderId> = enabled
        .iter()
        .copied()
        .filter(|provider| provider.is_custom())
        .collect();
    if enabled.contains(&default) && !providers.contains(&default) {
        providers.push(default);
    }
    let sources: Vec<ProviderId> = enabled
        .into_iter()
        .filter(|provider| !provider.is_custom() && !providers.contains(provider))
        .collect();
    providers.extend(sources);
    providers
}

/// Sort fetched rows into display order: provider block first, then the
/// provider's own row order, keeping quick picks out of the row list.
pub fn sort_sections(sections: &mut [HomeSection], providers: &[ProviderId]) {
    sections.sort_by_key(|section| {
        let provider_rank = providers
            .iter()
            .position(|&p| p == section.key.provider)
            .unwrap_or(usize::MAX);
        (provider_rank, section.key.kind)
    });
}

/// Row kinds `provider` may contribute (used for cache lookups and staleness).
pub fn planned_kinds(provider: ProviderId) -> &'static [HomeSectionKind] {
    use HomeSectionKind::{
        Artists, Discover, ForYou, MostPlayed, NewReleases, QuickPicks, RecentlyAdded,
        RecentlyPlayed, Starred, TopArtists, Trending,
    };
    match provider {
        ProviderId::YouTube => &[QuickPicks, ForYou, NewReleases, Trending],
        ProviderId::SoundCloud | ProviderId::Audius => &[Trending],
        ProviderId::Bandcamp => &[NewReleases],
        ProviderId::LastFm => &[TopArtists],
        ProviderId::Custom(_, _) => &[
            RecentlyAdded,
            RecentlyPlayed,
            MostPlayed,
            Starred,
            Discover,
            Artists,
        ],
        ProviderId::MusicBrainz | ProviderId::Local => &[],
    }
}

/// Fetch one provider's home rows. The caller runs this on a worker thread.
pub fn fetch_home(provider: ProviderId) -> Result<Vec<HomeSection>> {
    match provider {
        ProviderId::YouTube => super::youtube::home_sections(),
        ProviderId::SoundCloud => super::soundcloud::home_sections(),
        ProviderId::Bandcamp => super::bandcamp::home_sections(),
        ProviderId::Audius => super::audius::home_sections(),
        ProviderId::LastFm => super::lastfm::home_sections(),
        ProviderId::Custom(CustomProviderKind::Subsonic, _) => {
            super::subsonic::home_sections(provider)
        }
        ProviderId::Custom(CustomProviderKind::Jellyfin, _) => {
            super::jellyfin::home_sections(provider)
        }
        _ => Ok(Vec::new()),
    }
}

/// Finish a provider block: wrap `(kind, data)` pairs into [`HomeSection`]s
/// with the provider's identity and no provider-specific title.
pub fn provider_sections(
    provider: ProviderId,
    rows: impl IntoIterator<Item = (HomeSectionKind, HomeSectionData)>,
) -> Vec<HomeSection> {
    rows.into_iter()
        .filter(|(_, data)| !data.is_empty())
        .map(|(kind, data)| {
            HomeSection::new(HomeSectionKey::new(provider, kind), String::new(), data)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{
        catalog::{CardData, CustomProviderKind},
        library::LibraryKind,
    };

    fn card(id: &str) -> CardData {
        CardData::new(LibraryKind::Album, ProviderId::Bandcamp, id, id, "", "", "")
    }

    fn section(provider: ProviderId, kind: HomeSectionKind, title: &str) -> HomeSection {
        HomeSection::new(
            HomeSectionKey::new(provider, kind),
            title.to_string(),
            HomeSectionData::Cards(vec![card("a")]),
        )
    }

    #[test]
    fn provider_sections_drop_empty_rows() {
        let rows = provider_sections(
            ProviderId::Bandcamp,
            [
                (
                    HomeSectionKind::NewReleases,
                    HomeSectionData::Cards(vec![card("a")]),
                ),
                (
                    HomeSectionKind::Trending,
                    HomeSectionData::Cards(Vec::new()),
                ),
            ],
        );
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].key.kind, HomeSectionKind::NewReleases);
        assert_eq!(rows[0].key.provider, ProviderId::Bandcamp);
    }

    #[test]
    fn sections_sort_by_provider_block_then_kind() {
        let providers = [ProviderId::YouTube, ProviderId::Bandcamp];
        let mut sections = vec![
            section(ProviderId::Bandcamp, HomeSectionKind::NewReleases, "bc"),
            section(ProviderId::YouTube, HomeSectionKind::Trending, "yt trend"),
            section(ProviderId::YouTube, HomeSectionKind::NewReleases, "yt new"),
        ];
        sort_sections(&mut sections, &providers);
        let keys: Vec<_> = sections
            .iter()
            .map(|s| (s.key.provider, s.key.kind))
            .collect();
        assert_eq!(
            keys,
            vec![
                (ProviderId::YouTube, HomeSectionKind::NewReleases),
                (ProviderId::YouTube, HomeSectionKind::Trending),
                (ProviderId::Bandcamp, HomeSectionKind::NewReleases),
            ]
        );
    }

    #[test]
    fn custom_servers_plan_discovery_rows() {
        let provider = ProviderId::Custom(CustomProviderKind::Subsonic, 1);
        let kinds = planned_kinds(provider);
        for kind in [
            HomeSectionKind::RecentlyAdded,
            HomeSectionKind::Discover,
            HomeSectionKind::Artists,
        ] {
            assert!(kinds.contains(&kind), "{kind:?} missing");
        }
    }

    #[test]
    fn new_row_keys_round_trip_through_the_cache() {
        for kind in [HomeSectionKind::Discover, HomeSectionKind::Artists] {
            assert_eq!(HomeSectionKind::from_key(kind.key()), Some(kind));
        }
    }

    #[test]
    fn cache_keys_are_provider_and_kind() {
        assert_eq!(
            HomeSectionKey::new(ProviderId::YouTube, HomeSectionKind::QuickPicks).cache_key(),
            "youtube:quick_picks"
        );
    }
}
