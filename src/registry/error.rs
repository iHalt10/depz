use crate::git::GitError;
use crate::project::ProjectError;
use std::path::PathBuf;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum RegistryError {
    #[error("Failed to fetch the tags of '{name}' from {url} (check that this host can read the repository: ssh key, access rights)")]
    Fetch {
        name: String,
        url: String,
        #[source]
        source: GitError,
    },

    #[error("'{name}' is not in the cache yet (run 'depz update', or 'depz check --fetch')")]
    NotCached { name: String },

    #[error("Failed to prepare the cache of '{name}' in '{path}'")]
    Cache {
        name: String,
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("Invalid depz.toml in '{name}' at {commit}")]
    Manifest {
        name: String,
        commit: String,
        #[source]
        source: ProjectError,
    },

    #[error("Failed to read the cache of '{name}'")]
    Git {
        name: String,
        #[source]
        source: GitError,
    },
}
