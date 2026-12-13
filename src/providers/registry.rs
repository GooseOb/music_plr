//! Process-global provider enablement and the cached UI provider lists.

use std::sync::RwLock;

use super::types::ProviderId;

/// Providers the user switched off in Settings. Mirrored from
/// [`crate::data::config::Config::disabled_providers`] at startup and on every
/// toggle so the static provider lists can filter without threading the config
/// through every call site — the same reason the custom-provider registry is
/// process-global.
pub(super) static DISABLED_PROVIDERS: RwLock<Vec<ProviderId>> = RwLock::new(Vec::new());

/// Replace the set of providers switched off in Settings, rebuilding the
/// offered lists ([`ProviderId::all`] and friends) with it.
pub fn set_disabled_providers(providers: Vec<ProviderId>) {
    if let Ok(mut disabled) = DISABLED_PROVIDERS.write() {
        *disabled = providers;
    }
    refresh_provider_lists();
}

/// Snapshots of every provider list the UI offers, so the render path reads a
/// ready list instead of re-deriving it from the disabled set and the
/// custom-server registry on every frame. `None` until the first rebuild;
/// readers then fall back to building their list on the spot.
static OFFERED_LISTS: RwLock<Option<OfferedLists>> = RwLock::new(None);

/// One rebuild of the offered-provider lists.
#[derive(Debug, Default)]
pub(super) struct OfferedLists {
    pub(super) all: Vec<ProviderId>,
    pub(super) searchable: Vec<ProviderId>,
    pub(super) defaultable: Vec<ProviderId>,
    pub(super) header: Vec<ProviderId>,
    /// The registered custom servers, regardless of the disabled set: the
    /// artist-page section picker offers every kind of server.
    pub(super) custom_servers: Vec<ProviderId>,
}

/// Rebuild the offered lists. The one refresh point for anything they derive
/// from: the disabled set (via [`set_disabled_providers`]) and the custom-server
/// registry (via `custom_providers::set_registry`).
pub fn refresh_provider_lists() {
    if let Ok(mut offered) = OFFERED_LISTS.write() {
        *offered = Some(build_offered_lists());
    }
}

fn build_offered_lists() -> OfferedLists {
    let custom_servers = crate::data::custom_providers::all_provider_ids();
    let all: Vec<ProviderId> = ProviderId::builtin_all()
        .iter()
        .copied()
        .chain(custom_servers.iter().copied())
        .filter(|provider| provider.enabled())
        .collect();

    let searchable = all
        .iter()
        .copied()
        .filter(|provider| provider.capabilities().search)
        .collect();

    let defaultable = all
        .iter()
        .copied()
        .filter(|provider| {
            let caps = provider.capabilities();
            caps.stream && caps.download
        })
        .collect();

    let header = all
        .iter()
        .copied()
        .filter(|provider| provider.capabilities().artist_header)
        .collect();

    OfferedLists {
        all,
        searchable,
        defaultable,
        header,
        custom_servers,
    }
}

/// Snapshot of one cached list. Before the first rebuild (tests read earlier)
/// the list is built instead of read, so no caller sees an empty cache.
pub(super) fn cached_list(select: fn(&OfferedLists) -> &[ProviderId]) -> Vec<ProviderId> {
    if let Ok(offered) = OFFERED_LISTS.read() {
        if let Some(offered) = offered.as_ref() {
            return select(offered).to_vec();
        }
    }
    select(&build_offered_lists()).to_vec()
}
