use crate::project::ProjectError;
use crate::registry::RegistryError;
use crate::resolver::ResolveError;
use crate::workspace::WorkspaceError;
use std::path::PathBuf;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum AppError {
    #[error("Failed to load the project")]
    Project(#[from] ProjectError),

    #[error("Failed to read the dependencies")]
    Registry(#[from] RegistryError),

    #[error("Failed to resolve the dependencies")]
    Resolve(#[from] ResolveError),

    #[error("Failed to place the dependencies")]
    Workspace(#[from] WorkspaceError),

    #[error("'{path}' does not exist (run 'depz update')")]
    LockMissing { path: PathBuf },

    #[error("depz.lock does not match depz.toml (run 'depz update'):\n{}", details.join("\n"))]
    LockOutOfDate { details: Vec<String> },

    #[error("'{name}' is not in depz.lock")]
    UnknownPackage { name: String },

    #[error("Raising the named packages also changes other packages (pass --allow-other to accept):\n{}", changes.join("\n"))]
    OtherPackagesChange { changes: Vec<String> },

    #[error("The locked commit of '{name}' ({commit}) is not in its repository")]
    CommitNotFound { name: String, commit: String },
}

impl AppError {
    // NOTE: 1 = a problem was found in the dependencies or the checkout, 2 = depz could not run.
    pub fn exit_code(&self) -> i32 {
        match self {
            AppError::Resolve(ResolveError::Conflict { .. }) => 1,
            AppError::Workspace(WorkspaceError::Modified { .. } | WorkspaceError::LocalCommits { .. } | WorkspaceError::NotManaged { .. }) => 1,
            AppError::LockMissing { .. } | AppError::LockOutOfDate { .. } | AppError::OtherPackagesChange { .. } | AppError::CommitNotFound { .. } => 1,
            _ => 2,
        }
    }
}
