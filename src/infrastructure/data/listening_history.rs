//! Persistence identity of the listening history aggregate.

use crate::{application::ports::JsonStore, domain::listening::ListeningHistory};

impl JsonStore for ListeningHistory {
    const FILE: &'static str = "listening_history.json";
    const LOCATION: super::StoreLocation = super::StoreLocation::Data;
}
