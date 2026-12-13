//! Playlists context: which tracks a write will actually store.

use super::{catalog::ProviderId, library::Track};

/// Which of `tracks` a write will actually store. Snapshot playlists (S3)
/// keep whole tracks but skip ones they already hold; id-based servers keep
/// only tracks carrying an id on the target provider. Mirroring this in the
/// optimistic rows prevents the page showing tracks the server never stored.
pub fn plan_writable_tracks(
    tracks: &[Track],
    known: &[Track],
    snapshots: bool,
    provider: ProviderId,
) -> Vec<Track> {
    if snapshots {
        tracks
            .iter()
            .filter(|track| {
                !known
                    .iter()
                    .any(|existing| existing.cache_key() == track.cache_key())
            })
            .cloned()
            .collect()
    } else {
        tracks
            .iter()
            .filter(|track| track.provider_id(provider).is_some_and(|id| !id.is_empty()))
            .cloned()
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(id: &str, provider: ProviderId) -> Track {
        Track::from_provider(
            provider,
            id.into(),
            String::new(),
            id,
            "Artist",
            0,
            "",
            None,
            None,
        )
    }

    #[test]
    fn id_based_writes_keep_only_tracks_with_an_id_on_the_provider() {
        let good = track("1", ProviderId::YouTube);
        let other = track("2", ProviderId::Bandcamp);
        let planned = plan_writable_tracks(&[good.clone(), other], &[], false, ProviderId::YouTube);
        assert_eq!(planned, vec![good]);
    }

    #[test]
    fn snapshot_writes_skip_tracks_already_held() {
        let held = track("1", ProviderId::Local);
        let new = track("2", ProviderId::Local);
        let planned = plan_writable_tracks(
            &[held.clone(), new.clone()],
            &[held],
            true,
            ProviderId::Local,
        );
        assert_eq!(planned, vec![new]);
    }
}
