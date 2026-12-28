use super::common;
use crate::app::ExitStatus;
use crate::error::AppError;
use crate::project::lock::Lockfile;
use crate::project::Project;
use crate::resolver::Resolver;
use std::collections::BTreeMap;
use tracing::info;
use tracing::warn;

pub fn run(project: &Project, names: &[String], allow_other: bool) -> Result<ExitStatus, AppError> {
    let old_lock = Lockfile::load(&project.lock_path())?;

    // NOTE: With names, the other packages prefer their locked versions. Without names, everything goes to the newest allowed version.
    let mut preferences = BTreeMap::new();
    if !names.is_empty() {
        let lock = old_lock.as_ref().ok_or_else(|| AppError::LockMissing { path: project.lock_path() })?;
        for name in names {
            if lock.find(name).is_none() {
                return Err(AppError::UnknownPackage { name: name.clone() });
            }
        }
        for package in &lock.packages {
            if let (false, Some(version)) = (names.contains(&package.name), &package.version) {
                preferences.insert(package.name.clone(), version.clone());
            }
        }
    }

    let mut registry = common::registry(project, true);
    let resolution = Resolver::new(&mut registry, project.name(), &project.overrides, preferences).resolve(&project.manifest)?;
    let new_lock = common::lockfile_from(&resolution);

    if let (false, Some(old)) = (names.is_empty(), &old_lock) {
        let changes = changes_of_others(old, &new_lock, names);
        if !changes.is_empty() && !allow_other {
            return Err(AppError::OtherPackagesChange { changes });
        }
    }

    if project.has_overrides() {
        new_lock.write(&project.local_lock_path())?;
        warn!("Overrides are active: wrote {} and left depz.lock unchanged", project.local_lock_path().display());
        return Ok(ExitStatus::Success);
    }

    let changes = diff(old_lock.as_ref(), &new_lock);
    if changes.is_empty() && old_lock.as_ref() == Some(&new_lock) {
        info!("depz.lock is up to date");
        return Ok(ExitStatus::Success);
    }
    new_lock.write(&project.lock_path())?;
    for (_, change) in &changes {
        info!("{}", change);
    }
    info!("Wrote {}", project.lock_path().display());
    Ok(ExitStatus::Success)
}

fn changes_of_others(old: &Lockfile, new: &Lockfile, names: &[String]) -> Vec<String> {
    diff(Some(old), new)
        .into_iter()
        .filter(|(name, _)| !names.contains(name))
        .map(|(_, change)| format!("  {}", change))
        .collect()
}

// NOTE: Returns (package name, description of the change).
fn diff(old: Option<&Lockfile>, new: &Lockfile) -> Vec<(String, String)> {
    let Some(old) = old else {
        return new.packages.iter().map(|p| (p.name.clone(), format!("Added {}", p.describe()))).collect();
    };
    let mut changes = Vec::new();
    for package in &old.packages {
        match new.find(&package.name) {
            Some(n) if n == package => {}
            Some(n) => changes.push((
                package.name.clone(),
                format!("Changed {} -> {}", package.describe(), n.version.as_ref().map(|v| v.to_string()).unwrap_or_else(|| n.describe())),
            )),
            None => changes.push((package.name.clone(), format!("Removed {}", package.describe()))),
        }
    }
    for package in &new.packages {
        if old.find(&package.name).is_none() {
            changes.push((package.name.clone(), format!("Added {}", package.describe())));
        }
    }
    changes
}
