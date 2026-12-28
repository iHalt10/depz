use crate::git::GitError;
use crate::registry::RegistryError;
use std::path::PathBuf;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum WorkspaceError {
    #[error("'{path}' has local changes; commit or remove them first (depz does not overwrite them)")]
    Modified { path: PathBuf },

    #[error("'{path}' is at {head}, which is not a released commit; it may hold local commits (depz does not overwrite them)")]
    LocalCommits { path: PathBuf, head: String },

    #[error("'{path}' exists but is not a repository placed by depz; move it away first")]
    NotManaged { path: PathBuf },

    #[error("No checkout path was planned for '{name}'")]
    NoPlace { name: String },

    #[error("Failed to access '{path}'")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("Failed to run git in '{path}'")]
    Git {
        path: PathBuf,
        #[source]
        source: GitError,
    },

    #[error("Failed to read the cache")]
    Registry(#[from] RegistryError),
}
