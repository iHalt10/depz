use super::error::WorkspaceError;
use crate::git::git;
use crate::registry::Registry;
use std::collections::BTreeMap;
use std::fs;
use std::io::ErrorKind;
use std::os::unix::fs::symlink;
use std::path::Path;
use std::path::PathBuf;

pub enum Inspection {
    Missing,
    Link { target: PathBuf },
    Checkout { head: String, dirty: bool },
    Unmanaged,
}

pub enum Placement {
    UpToDate,
    Placed,
    Linked,
}

// NOTE: Places each package at the path the project chose for it: a clone at a detached commit, or a link to an override.
pub struct Workspace {
    plan: BTreeMap<String, PathBuf>,
}

impl Workspace {
    pub fn new(plan: BTreeMap<String, PathBuf>) -> Self {
        Self { plan }
    }

    pub fn path(&self, name: &str) -> Option<&Path> {
        self.plan.get(name).map(|p| p.as_path())
    }

    pub fn inspect(path: &Path) -> Result<Inspection, WorkspaceError> {
        let meta = match fs::symlink_metadata(path) {
            Ok(meta) => meta,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Inspection::Missing),
            Err(e) => return Err(WorkspaceError::Io { path: path.to_path_buf(), source: e }),
        };
        if meta.file_type().is_symlink() {
            let target = fs::read_link(path).map_err(|e| WorkspaceError::Io { path: path.to_path_buf(), source: e })?;
            return Ok(Inspection::Link { target });
        }
        let git_error = |e| WorkspaceError::Git { path: path.to_path_buf(), source: e };
        if !meta.is_dir() || !git::is_repository_root(path).map_err(git_error)? {
            return Ok(Inspection::Unmanaged);
        }
        let head = git::head(path).map_err(git_error)?;
        let dirty = git::is_dirty(path).map_err(git_error)?;
        Ok(Inspection::Checkout { head, dirty })
    }

    // NOTE: Refuses to replace a checkout with local changes or local commits.
    fn ensure_replaceable(registry: &Registry, name: &str, path: &Path, head: &str, dirty: bool) -> Result<(), WorkspaceError> {
        if dirty {
            return Err(WorkspaceError::Modified { path: path.to_path_buf() });
        }
        if !registry.has_commit(name, head)? {
            return Err(WorkspaceError::LocalCommits {
                path: path.to_path_buf(),
                head: head.to_string(),
            });
        }
        Ok(())
    }

    pub fn place(&self, registry: &Registry, name: &str, commit: &str, url: &str) -> Result<Placement, WorkspaceError> {
        let path = self.planned(name)?;
        match Self::inspect(&path)? {
            Inspection::Checkout { head, dirty } => {
                if head == commit && !dirty {
                    return Ok(Placement::UpToDate);
                }
                Self::ensure_replaceable(registry, name, &path, &head, dirty)?;
            }
            Inspection::Link { .. } => fs::remove_file(&path).map_err(|e| WorkspaceError::Io { path: path.clone(), source: e })?,
            Inspection::Unmanaged => return Err(WorkspaceError::NotManaged { path }),
            Inspection::Missing => {}
        }

        let parent = parent_of(&path)?;
        fs::create_dir_all(&parent).map_err(|e| WorkspaceError::Io { path: parent.clone(), source: e })?;
        let tmp = parent.join(format!(".depz-tmp-{}", name));
        remove_dir_if_exists(&tmp)?;
        if let Err(e) = Self::clone_into(&registry.db_path(name), &tmp, commit, url) {
            let _ = fs::remove_dir_all(&tmp);
            return Err(e);
        }
        Self::swap(&tmp, &path, &parent, name)?;
        Ok(Placement::Placed)
    }

    fn planned(&self, name: &str) -> Result<PathBuf, WorkspaceError> {
        self.plan.get(name).cloned().ok_or_else(|| WorkspaceError::NoPlace { name: name.to_string() })
    }

    fn clone_into(db: &Path, tmp: &Path, commit: &str, url: &str) -> Result<(), WorkspaceError> {
        let git_error = |e| WorkspaceError::Git { path: tmp.to_path_buf(), source: e };
        git::clone_local(db, tmp).map_err(git_error)?;
        git::checkout_detach(tmp, commit).map_err(git_error)?;
        git::set_origin(tmp, url).map_err(git_error)?;
        Ok(())
    }

    // NOTE: Moves the old checkout aside before renaming the new one in, so a failure never leaves a half-written directory.
    fn swap(tmp: &Path, path: &Path, parent: &Path, name: &str) -> Result<(), WorkspaceError> {
        let io_error = |p: &Path| {
            let p = p.to_path_buf();
            move |e| WorkspaceError::Io { path: p, source: e }
        };
        if path.exists() {
            let old = parent.join(format!(".depz-old-{}", name));
            remove_dir_if_exists(&old)?;
            fs::rename(path, &old).map_err(io_error(path))?;
            fs::rename(tmp, path).map_err(io_error(path))?;
            fs::remove_dir_all(&old).map_err(io_error(&old))?;
        } else {
            fs::rename(tmp, path).map_err(io_error(path))?;
        }
        Ok(())
    }

    pub fn link(&self, registry: &Registry, name: &str, target: &Path) -> Result<Placement, WorkspaceError> {
        let path = self.planned(name)?;
        match Self::inspect(&path)? {
            Inspection::Link { target: current } if current == target => return Ok(Placement::UpToDate),
            Inspection::Link { .. } => fs::remove_file(&path).map_err(|e| WorkspaceError::Io { path: path.clone(), source: e })?,
            Inspection::Checkout { head, dirty } => {
                Self::ensure_replaceable(registry, name, &path, &head, dirty)?;
                fs::remove_dir_all(&path).map_err(|e| WorkspaceError::Io { path: path.clone(), source: e })?;
            }
            Inspection::Unmanaged => return Err(WorkspaceError::NotManaged { path }),
            Inspection::Missing => {}
        }
        let parent = parent_of(&path)?;
        fs::create_dir_all(&parent).map_err(|e| WorkspaceError::Io { path: parent.clone(), source: e })?;
        symlink(target, &path).map_err(|e| WorkspaceError::Io { path: path.clone(), source: e })?;
        Ok(Placement::Linked)
    }

    // NOTE: Entries in the default checkout directory that nothing is planned for. depz reports them but does not delete them.
    pub fn extra_entries(&self, dir: &Path) -> Result<Vec<PathBuf>, WorkspaceError> {
        let entries = match fs::read_dir(dir) {
            Ok(entries) => entries,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(WorkspaceError::Io { path: dir.to_path_buf(), source: e }),
        };
        let mut extra = Vec::new();
        for entry in entries {
            let entry = entry.map_err(|e| WorkspaceError::Io { path: dir.to_path_buf(), source: e })?;
            let path = entry.path();
            let hidden = entry.file_name().to_string_lossy().starts_with('.');
            let used = self.plan.values().any(|planned| planned.starts_with(&path));
            if !hidden && !used {
                extra.push(path);
            }
        }
        extra.sort();
        Ok(extra)
    }
}

fn parent_of(path: &Path) -> Result<PathBuf, WorkspaceError> {
    path.parent().map(|p| p.to_path_buf()).ok_or_else(|| WorkspaceError::NotManaged { path: path.to_path_buf() })
}

fn remove_dir_if_exists(path: &Path) -> Result<(), WorkspaceError> {
    match fs::remove_dir_all(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
        Err(e) => Err(WorkspaceError::Io { path: path.to_path_buf(), source: e }),
    }
}
