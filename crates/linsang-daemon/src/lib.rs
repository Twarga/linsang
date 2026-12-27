#![deny(unsafe_op_in_unsafe_fn)]
#[cfg(not(target_pointer_width = "64"))]
compile_error!("linsangd requires a 64-bit target");

pub mod autogear;
pub mod backend;
pub mod engine;
pub mod prefix_freeze;
pub mod probe;
pub mod sandbox;
mod schemas;
pub mod server;
pub mod tokenjump;

#[derive(Debug, thiserror::Error)]
pub enum DaemonError {
    #[error("{0}")]
    Invalid(String),
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    #[error(transparent)]
    Pack(#[from] linsang_zeropack::ZeroPackError),
    #[error(transparent)]
    Patch(#[from] linsang_deltalock::DeltaLockError),
    #[error(transparent)]
    Site(#[from] linsang_siteforge::SiteForgeError),
    #[error(transparent)]
    Doc(#[from] linsang_docvault::DocVaultError),
    #[error(transparent)]
    Index(#[from] linsang_microindex::MicroIndexError),
}
pub type Result<T> = std::result::Result<T, DaemonError>;
pub fn err(msg: impl std::fmt::Display) -> DaemonError {
    DaemonError::Invalid(msg.to_string())
}
