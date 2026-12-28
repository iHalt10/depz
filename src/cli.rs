use crate::logging::LogLevel;
use clap::Parser;
use clap::Subcommand;
use std::path::PathBuf;

#[derive(Parser)]
#[command(name = env!("CARGO_PKG_NAME"))]
#[command(version = env!("CARGO_PKG_VERSION"))]
#[command(about = "Resolve git dependencies by semantic version tags")]
#[command(long_about = None)]
pub struct Cli {
    /// Run as if started in this directory
    #[arg(short = 'C', long, value_name = "DIR", default_value = ".")]
    pub directory: PathBuf,

    #[arg(long, value_enum, default_value = "info")]
    pub log_level: LogLevel,

    #[arg(long)]
    pub log_json: bool,

    #[command(subcommand)]
    pub command: Command,
}

#[derive(Subcommand)]
pub enum Command {
    /// Resolve the dependencies again and write depz.lock
    Update {
        /// Raise only these packages. The others keep their locked versions if possible
        names: Vec<String>,

        /// Allow other packages to change when raising the named ones
        #[arg(long)]
        allow_other: bool,
    },

    /// Place the locked versions into the checkout directory
    Checkout,

    /// Check that depz.lock matches the manifests
    Check {
        /// Fetch the tags first and check that they were not moved
        #[arg(long)]
        fetch: bool,
    },

    /// Show the dependency tree of the locked versions
    Tree,

    /// Show newer versions of the locked packages
    Outdated,
}
