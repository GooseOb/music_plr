//! Ports implemented by infrastructure adapters.

use serde::{de::DeserializeOwned, Serialize};

#[derive(Clone, Copy)]
pub enum StoreLocation {
    Config,
    Data,
    Cache,
}

/// A JSON-backed store's identity. Implementors declare the file and its base
/// directory; the file I/O itself lives in `infrastructure::data`, which owns
/// the platform paths and the read/write policy. A missing, corrupt or
/// unwritable file degrades to the default value.
pub trait JsonStore: Serialize + DeserializeOwned + Default {
    const FILE: &'static str;
    const LOCATION: StoreLocation = StoreLocation::Config;

    fn after_load(&mut self) {}
}
