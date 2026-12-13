//! Process-global provider enablement, capabilities and the cached UI lists.
//!
//! The domain defines what each provider *is*; this module owns the runtime
//! facts layered on top of it: which providers the user switched off, which
//! custom servers are configured, whether `yt-dlp` is installed, and the
//! offered lists derived from them.

use std::borrow::Cow;
#[cfg(not(test))]
use std::sync::RwLock;

use crate::{
    domain::catalog::{ProviderCaps, ProviderId},
    infrastructure::{data::custom_providers, support::deps},
};

/// The provider lists the UI offers, filtered by enablement and capability.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct ProviderLists {
    all: Vec<ProviderId>,
    searchable: Vec<ProviderId>,
    defaultable: Vec<ProviderId>,
    header: Vec<ProviderId>,
    /// Registered custom servers regardless of the disabled set.
    custom_servers: Vec<ProviderId>,
}

/// Providers the user switched off in Settings. Mirrored from
/// [`crate::infrastructure::data::config::Config::disabled_providers`] at startup
/// and on every toggle so the static provider lists can filter without threading
/// the config through every call site.
///
/// Tests get a per-thread copy so one test toggling a provider cannot change
/// what another test running in parallel sees.
#[cfg(not(test))]
static DISABLED_PROVIDERS: RwLock<Vec<ProviderId>> = RwLock::new(Vec::new());

#[cfg(test)]
thread_local! {
    static DISABLED_PROVIDERS: std::cell::RefCell<Vec<ProviderId>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// Replace the set of providers switched off in Settings, rebuilding the
/// offered lists ([`all`] and friends) with it.
pub fn set_disabled_providers(providers: Vec<ProviderId>) {
    write_disabled(providers);
    refresh_provider_lists();
}

#[cfg(not(test))]
fn write_disabled(providers: Vec<ProviderId>) {
    if let Ok(mut disabled) = DISABLED_PROVIDERS.write() {
        *disabled = providers;
    }
}

#[cfg(test)]
fn write_disabled(providers: Vec<ProviderId>) {
    DISABLED_PROVIDERS.with(|disabled| *disabled.borrow_mut() = providers);
}

#[cfg(not(test))]
fn is_disabled(provider: ProviderId) -> bool {
    DISABLED_PROVIDERS
        .read()
        .is_ok_and(|disabled| disabled.contains(&provider))
}

#[cfg(test)]
fn is_disabled(provider: ProviderId) -> bool {
    DISABLED_PROVIDERS.with(|disabled| disabled.borrow().contains(&provider))
}

/// Snapshots of every provider list the UI offers, so the render path reads a
/// ready list instead of re-deriving it from the disabled set and the
/// custom-server registry on every frame. `None` until the first rebuild;
/// readers then fall back to building their list on the spot. Per-thread in
/// tests for the same reason as [`DISABLED_PROVIDERS`].
#[cfg(not(test))]
static OFFERED_LISTS: RwLock<Option<ProviderLists>> = RwLock::new(None);

#[cfg(test)]
thread_local! {
    static OFFERED_LISTS: std::cell::RefCell<Option<ProviderLists>> =
        const { std::cell::RefCell::new(None) };
}

/// Rebuild the offered lists. The one refresh point for anything they derive
/// from: the disabled set (via [`set_disabled_providers`]) and the custom-server
/// registry (via `custom_providers::set_registry`).
pub fn refresh_provider_lists() {
    write_offered(Some(build_offered_lists()));
}

#[cfg(not(test))]
fn write_offered(lists: Option<ProviderLists>) {
    if let Ok(mut offered) = OFFERED_LISTS.write() {
        *offered = lists;
    }
}

#[cfg(test)]
fn write_offered(lists: Option<ProviderLists>) {
    OFFERED_LISTS.with(|offered| *offered.borrow_mut() = lists);
}

pub fn all() -> Vec<ProviderId> {
    cached_list(|lists| &lists.all)
}

pub fn searchable() -> Vec<ProviderId> {
    cached_list(|lists| &lists.searchable)
}

pub fn defaultable() -> Vec<ProviderId> {
    cached_list(|lists| &lists.defaultable)
}

pub fn header_providers() -> Vec<ProviderId> {
    cached_list(|lists| &lists.header)
}

/// Registered custom servers regardless of the disabled set.
pub fn custom_servers() -> Vec<ProviderId> {
    cached_list(|lists| &lists.custom_servers)
}

/// Every provider identity known to the app, including switched-off ones.
pub fn known() -> Vec<ProviderId> {
    let mut providers = ProviderId::builtin_all().to_vec();
    providers.extend(custom_servers());
    providers
}

/// Whether this provider is switched on. Disabled providers are hidden from
/// every picker, while tracks carrying the identity keep playing.
pub fn enabled(provider: ProviderId) -> bool {
    !is_disabled(provider)
}

/// Capabilities as the app can actually use them right now: a provider that
/// streams through `yt-dlp` loses stream/download while the tool is missing,
/// and a custom server that is no longer configured has none.
pub fn capabilities(provider: ProviderId) -> ProviderCaps {
    let base = provider.base_capabilities();
    match provider {
        ProviderId::YouTube | ProviderId::SoundCloud => {
            let yt_dlp = deps::availability().yt_dlp;
            ProviderCaps {
                stream: base.stream && yt_dlp,
                download: base.download && yt_dlp,
                ..base
            }
        }
        ProviderId::Custom(kind, id) => {
            if custom_providers::contains(kind, id) {
                base
            } else {
                ProviderCaps::NONE
            }
        }
        _ => base,
    }
}

/// Display name: the brand name for built-in providers, the configured name
/// for a custom server (falling back to its kind's label).
pub fn display_name(provider: ProviderId) -> Cow<'static, str> {
    match provider {
        ProviderId::Custom(kind, id) => custom_providers::display_name(kind, id)
            .map_or_else(|| Cow::Borrowed(kind.label()), Cow::Owned),
        other => other.name(),
    }
}

fn build_offered_lists() -> ProviderLists {
    let custom_servers = custom_providers::all_provider_ids();
    let all: Vec<ProviderId> = ProviderId::builtin_all()
        .iter()
        .copied()
        .chain(custom_servers.iter().copied())
        .filter(|provider| enabled(*provider))
        .collect();

    let searchable = all
        .iter()
        .copied()
        .filter(|provider| capabilities(*provider).search)
        .collect();

    let defaultable = all
        .iter()
        .copied()
        .filter(|provider| {
            let caps = capabilities(*provider);
            caps.stream && caps.download
        })
        .collect();

    let header = all
        .iter()
        .copied()
        .filter(|provider| capabilities(*provider).artist_header)
        .collect();

    ProviderLists {
        all,
        searchable,
        defaultable,
        header,
        custom_servers,
    }
}

#[cfg(not(test))]
fn cached_list(select: fn(&ProviderLists) -> &[ProviderId]) -> Vec<ProviderId> {
    OFFERED_LISTS
        .read()
        .ok()
        .and_then(|offered| offered.as_ref().map(|lists| select(lists).to_vec()))
        .unwrap_or_else(|| select(&build_offered_lists()).to_vec())
}

#[cfg(test)]
fn cached_list(select: fn(&ProviderLists) -> &[ProviderId]) -> Vec<ProviderId> {
    OFFERED_LISTS.with(|offered| {
        offered.borrow().as_ref().map_or_else(
            || select(&build_offered_lists()).to_vec(),
            |lists| select(lists).to_vec(),
        )
    })
}
