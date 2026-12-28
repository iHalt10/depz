use crate::error::AppError;
use crate::project::lock::LockedPackage;
use crate::project::lock::Lockfile;
use crate::project::manifest::DependencySpec;
use crate::project::manifest::Manifest;
use crate::project::manifest::MANIFEST_FILE;
use crate::project::Project;
use crate::registry::Registry;
use crate::resolver::resolver::Resolution;
use crate::resolver::resolver::Source;
use std::collections::BTreeMap;
use std::path::Path;

pub fn registry(project: &Project, fetch_allowed: bool) -> Registry {
    Registry::new(project.db_dir(), fetch_allowed)
}

pub fn load_lock(path: &Path) -> Result<Lockfile, AppError> {
    Lockfile::load(path)?.ok_or_else(|| AppError::LockMissing { path: path.to_path_buf() })
}

pub fn lockfile_from(resolution: &Resolution) -> Lockfile {
    let packages = resolution
        .packages
        .iter()
        .map(|(name, resolved)| {
            let (version, commit, path) = match &resolved.source {
                Source::Tag { version, commit } => (Some(version.clone()), Some(commit.clone()), None),
                Source::Local { path } => (None, None, Some(path.clone())),
            };
            LockedPackage {
                name: name.clone(),
                git: resolved.git.clone(),
                version,
                commit,
                path,
                dependencies: resolved.dependencies.keys().cloned().collect(),
            }
        })
        .collect();
    Lockfile::new(packages)
}

// NOTE: Checks the direct dependencies of the project against the lock. Used before checkout and by check.
pub fn direct_problems(manifest: &Manifest, lock: &Lockfile) -> Vec<String> {
    let mut problems = Vec::new();
    for (name, spec) in &manifest.dependencies {
        problems.extend(requirement_problems(&manifest.package.name, name, spec, lock));
    }
    problems
}

pub fn requirement_problems(from: &str, name: &str, spec: &DependencySpec, lock: &Lockfile) -> Vec<String> {
    let Some(locked) = lock.find(name) else {
        return vec![format!("{} requires '{}', which is not in the lock", from, name)];
    };
    let mut problems = Vec::new();
    if locked.git != spec.git {
        problems.push(format!("{} refers to '{}' at '{}', but the lock has '{}'", from, name, spec.git, locked.git));
    }
    if let Some(version) = &locked.version {
        if !spec.version.matches(version) {
            problems.push(format!("{} requires {} \"{}\", but the lock has {}", from, name, spec.version, version));
        }
    }
    problems
}

// NOTE: Reads the dependencies of a locked package from the cache (tagged) or from the override's work tree (local).
pub fn locked_dependencies(registry: &mut Registry, locked: &LockedPackage) -> Result<BTreeMap<String, DependencySpec>, AppError> {
    let manifest = match (&locked.commit, &locked.path) {
        (Some(commit), _) => {
            registry.prepare(&locked.name, &locked.git)?;
            registry.manifest_at(&locked.name, commit)?
        }
        (None, Some(path)) => {
            let file = path.join(MANIFEST_FILE);
            if file.is_file() {
                Some(Manifest::load(&file)?)
            } else {
                None
            }
        }
        (None, None) => None,
    };
    Ok(manifest.map(|m| m.dependencies).unwrap_or_default())
}
