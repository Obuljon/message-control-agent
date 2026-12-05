//! Platform services that sit outside the domain and runtime layers.

pub mod credentials;

pub use credentials::{MockCredentialStore, OsCredentialStore};
