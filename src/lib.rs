// NOTE: The layout follows vmanager: <module>/<module>.rs next to <module>/error.rs, and errors carry their context (paths, names) by value.
#![allow(clippy::module_inception)]
#![allow(clippy::result_large_err)]

pub mod app;
pub mod cli;
pub mod error;
pub mod logging;

pub mod project {
    pub mod error;
    pub mod local;
    pub mod lock;
    pub mod manifest;
    pub mod project;
    pub use error::ProjectError;
    pub use project::Project;
}

pub mod git {
    pub mod error;
    pub mod git;
    pub use error::GitError;
}

pub mod registry {
    pub mod error;
    pub mod registry;
    pub use error::RegistryError;
    pub use registry::Registry;
}

pub mod resolver {
    pub mod error;
    pub mod resolver;
    pub use error::ResolveError;
    pub use resolver::Resolver;
}

pub mod workspace {
    pub mod error;
    pub mod workspace;
    pub use error::WorkspaceError;
    pub use workspace::Workspace;
}

pub mod commands {
    pub mod check;
    pub mod checkout;
    pub mod common;
    pub mod outdated;
    pub mod tree;
    pub mod update;
}
