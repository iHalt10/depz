use super::common;
use crate::app::ExitStatus;
use crate::error::AppError;
use crate::project::Project;
use crate::workspace::workspace::Placement;
use crate::workspace::Workspace;
use tracing::info;
use tracing::warn;

pub fn run(project: &Project) -> Result<ExitStatus, AppError> {
    let lock = common::load_lock(&project.active_lock_path())?;
    let problems = common::direct_problems(&project.manifest, &lock);
    if !problems.is_empty() {
        return Err(AppError::LockOutOfDate {
            details: problems.into_iter().map(|p| format!("  {}", p)).collect(),
        });
    }

    // NOTE: Fetches only when the locked commit is not in the cache, so checkout works offline once the cache is filled.
    let mut registry = common::registry(project, false);
    let names: Vec<String> = lock.packages.iter().map(|p| p.name.clone()).collect();
    let workspace = Workspace::new(project.checkout_plan(&names)?);
    for package in &lock.packages {
        let placement = match (&package.commit, &package.path) {
            (Some(commit), _) => {
                let db = registry.db_path(&package.name);
                if !db.exists() || !registry.has_commit(&package.name, commit)? {
                    let mut fetching = common::registry(project, true);
                    fetching.prepare(&package.name, &package.git)?;
                    if !fetching.has_commit(&package.name, commit)? {
                        return Err(AppError::CommitNotFound {
                            name: package.name.clone(),
                            commit: commit.clone(),
                        });
                    }
                }
                registry.prepare(&package.name, &package.git)?;
                workspace.place(&registry, &package.name, commit, &package.git)?
            }
            (None, Some(path)) => workspace.link(&registry, &package.name, path)?,
            (None, None) => continue,
        };
        match placement {
            Placement::UpToDate => info!("{} is up to date", package.describe()),
            Placement::Placed => info!("Placed {}", package.describe()),
            Placement::Linked => info!("Linked {}", package.describe()),
        }
    }

    if let Some(dir) = project.default_checkout_parent() {
        for extra in workspace.extra_entries(&dir)? {
            warn!("'{}' is not in the lock (depz leaves it as it is)", extra.display());
        }
    }
    Ok(ExitStatus::Success)
}
