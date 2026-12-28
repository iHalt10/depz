use std::path::PathBuf;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ProjectError {
    #[error("No depz.toml in '{dir}'")]
    ManifestNotFound { dir: PathBuf },

    #[error("Failed to open the project directory '{dir}'")]
    Directory {
        dir: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("Failed to read '{path}'")]
    Read {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("Failed to parse '{origin}'")]
    Parse {
        origin: String,
        #[source]
        source: toml::de::Error,
    },

    #[error("Invalid package name '{name}' (use letters, digits, '_' and '-'; do not start with '.')")]
    InvalidName { name: String },

    #[error("Package '{name}' depends on itself")]
    SelfDependency { name: String },

    #[error("Unsupported lock_version {found} in '{path}' (this depz reads {expected})")]
    LockVersion { path: PathBuf, found: u32, expected: u32 },

    #[error("Failed to serialize the lock")]
    LockSerialize {
        #[source]
        source: toml::ser::Error,
    },

    #[error("Failed to write '{path}'")]
    Write {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("'{manifest}' has no default checkout; add:\n[workspace]\ndefault_checkout = \"<directory>/{{name}}\"")]
    DefaultCheckoutMissing { manifest: PathBuf },

    #[error("default_checkout '{value}' must contain {{name}}, which is replaced with each package name (for example \"lib/{{name}}\")")]
    DefaultCheckoutWithoutName { value: String },

    #[error("Checkout path '{path}' must be a relative path inside the project (no '..', not absolute)")]
    CheckoutOutside { path: String },

    #[error("Checkout paths overlap: '{first}' at '{first_path}' and '{second}' at '{second_path}'")]
    CheckoutOverlap {
        first: String,
        first_path: PathBuf,
        second: String,
        second_path: PathBuf,
    },

    #[error("Override path of '{name}' does not exist: '{path}'")]
    OverridePath {
        name: String,
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
}
