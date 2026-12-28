use crate::project::ProjectError;
use crate::registry::RegistryError;
use std::path::PathBuf;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ResolveError {
    #[error("{report}")]
    Conflict { report: String },

    #[error("'{from}' refers to '{expected}', but the depz.toml of {expected} {version} names the package '{found}'")]
    NameMismatch { expected: String, found: String, version: String, from: String },

    #[error("'{name}' is referred to by two URLs: '{first}' and '{second}' (from '{from}')")]
    UrlMismatch { name: String, first: String, second: String, from: String },

    #[error("'{from}' depends on '{name}', which is the project itself")]
    CycleToRoot { name: String, from: String },

    #[error("Failed to read the override of '{name}' in '{path}'")]
    Override {
        name: String,
        path: PathBuf,
        #[source]
        source: ProjectError,
    },

    #[error("Failed to read a dependency")]
    Registry(#[from] RegistryError),
}
