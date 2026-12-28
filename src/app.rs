use crate::cli::Command;
use crate::commands;
use crate::error::AppError;
use crate::project::Project;
use std::path::Path;
use tracing::warn;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExitStatus {
    Success,
    Problems,
    Overrides,
}

impl ExitStatus {
    pub fn code(self) -> i32 {
        match self {
            ExitStatus::Success => 0,
            ExitStatus::Problems => 1,
            ExitStatus::Overrides => 3,
        }
    }
}

pub struct App {
    project: Project,
}

impl App {
    pub fn new(directory: &Path) -> Result<Self, AppError> {
        Ok(Self { project: Project::open(directory)? })
    }

    pub fn execute(&self, command: Command) -> Result<ExitStatus, AppError> {
        for (name, path) in &self.project.overrides {
            warn!("Override active: {} -> {}", name, path.display());
        }

        match command {
            Command::Update { names, allow_other } => commands::update::run(&self.project, &names, allow_other),
            Command::Checkout => commands::checkout::run(&self.project),
            Command::Check { fetch } => commands::check::run(&self.project, fetch),
            Command::Tree => commands::tree::run(&self.project),
            Command::Outdated => commands::outdated::run(&self.project),
        }
    }
}
