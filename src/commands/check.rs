use super::common;
use crate::app::ExitStatus;
use crate::error::AppError;
use crate::project::lock::Lockfile;
use crate::project::manifest::has_upper_bound;
use crate::project::Project;
use crate::registry::Registry;
use crate::workspace::workspace::Inspection;
use crate::workspace::Workspace;
use std::collections::BTreeSet;
use tracing::info;
use tracing::warn;

pub fn run(project: &Project, fetch: bool) -> Result<ExitStatus, AppError> {
    let Some(lock) = Lockfile::load(&project.lock_path())? else {
        warn!("depz.lock does not exist (run 'depz update')");
        return Ok(ExitStatus::Problems);
    };

    let mut registry = common::registry(project, fetch);
    let mut problems = common::direct_problems(&project.manifest, &lock);
    problems.extend(transitive_problems(&mut registry, &lock)?);
    problems.extend(unused_problems(project, &lock));
    problems.extend(tag_problems(&mut registry, &lock)?);
    problems.extend(checkout_problems(project, &lock)?);

    warn_unbounded(project, &mut registry, &lock)?;

    for problem in &problems {
        warn!("{}", problem);
    }
    if !problems.is_empty() {
        warn!("{} problem(s) found", problems.len());
        return Ok(ExitStatus::Problems);
    }
    if project.has_overrides() {
        info!("depz.lock is consistent, but overrides are active");
        return Ok(ExitStatus::Overrides);
    }
    info!("depz.lock is consistent");
    Ok(ExitStatus::Success)
}

// NOTE: Each locked version's own depz.toml must be satisfied by the lock, and the lock must list exactly those dependencies.
fn transitive_problems(registry: &mut Registry, lock: &Lockfile) -> Result<Vec<String>, AppError> {
    let mut problems = Vec::new();
    for package in &lock.packages {
        if package.path.is_some() {
            problems.push(format!("depz.lock holds a local path for '{}'", package.name));
            continue;
        }
        let dependencies = common::locked_dependencies(registry, package)?;
        for (name, spec) in &dependencies {
            problems.extend(common::requirement_problems(&package.describe(), name, spec, lock));
        }
        let listed: BTreeSet<&String> = package.dependencies.iter().collect();
        let actual: BTreeSet<&String> = dependencies.keys().collect();
        if listed != actual {
            problems.push(format!("the lock lists {:?} as dependencies of {}, but its depz.toml has {:?}", listed, package.describe(), actual));
        }
    }
    Ok(problems)
}

fn unused_problems(project: &Project, lock: &Lockfile) -> Vec<String> {
    let mut reached = BTreeSet::new();
    let mut pending: Vec<String> = project.manifest.dependencies.keys().cloned().collect();
    while let Some(name) = pending.pop() {
        if !reached.insert(name.clone()) {
            continue;
        }
        if let Some(package) = lock.find(&name) {
            pending.extend(package.dependencies.iter().cloned());
        }
    }
    lock.packages
        .iter()
        .filter(|p| !reached.contains(&p.name))
        .map(|p| format!("{} is in the lock but nothing uses it", p.describe()))
        .collect()
}

// NOTE: A tag that was moved after locking points to a different commit. With --fetch, this compares against the remote.
fn tag_problems(registry: &mut Registry, lock: &Lockfile) -> Result<Vec<String>, AppError> {
    let mut problems = Vec::new();
    for package in &lock.packages {
        let (Some(version), Some(commit)) = (&package.version, &package.commit) else {
            continue;
        };
        registry.prepare(&package.name, &package.git)?;
        match registry.tag_commit(&package.name, version)? {
            None => problems.push(format!("tag v{} of '{}' no longer exists", version, package.name)),
            Some(tagged) if &tagged != commit => problems.push(format!("tag v{} of '{}' now points to {}, but the lock has {}", version, package.name, tagged, commit)),
            Some(_) => {}
        }
    }
    Ok(problems)
}

fn checkout_problems(project: &Project, lock: &Lockfile) -> Result<Vec<String>, AppError> {
    let names: Vec<String> = lock.packages.iter().map(|p| p.name.clone()).collect();
    let workspace = Workspace::new(project.checkout_plan(&names)?);
    let mut problems = Vec::new();
    for package in &lock.packages {
        let (Some(commit), Some(path)) = (&package.commit, workspace.path(&package.name)) else {
            continue;
        };
        match Workspace::inspect(path)? {
            Inspection::Missing => {}
            Inspection::Link { .. } if project.overrides.contains_key(&package.name) => {}
            Inspection::Link { target } => problems.push(format!("'{}' is a link to '{}' but no override is active (run 'depz checkout')", path.display(), target.display())),
            Inspection::Unmanaged => problems.push(format!("'{}' is not a repository placed by depz", path.display())),
            Inspection::Checkout { head, dirty } => {
                if &head != commit {
                    problems.push(format!("'{}' is at {}, but the lock has {} (run 'depz checkout')", path.display(), head, commit));
                }
                if dirty {
                    problems.push(format!("'{}' has local changes", path.display()));
                }
            }
        }
    }
    Ok(problems)
}

fn warn_unbounded(project: &Project, registry: &mut Registry, lock: &Lockfile) -> Result<(), AppError> {
    for (name, spec) in &project.manifest.dependencies {
        if !has_upper_bound(&spec.version) {
            warn!("{} requires {} \"{}\" without an upper bound", project.name(), name, spec.version);
        }
    }
    for package in &lock.packages {
        for (name, spec) in common::locked_dependencies(registry, package)? {
            if !has_upper_bound(&spec.version) {
                warn!("{} requires {} \"{}\" without an upper bound", package.describe(), name, spec.version);
            }
        }
    }
    Ok(())
}
