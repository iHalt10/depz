use super::error::RegistryError;
use crate::git::git;
use crate::project::manifest::Manifest;
use crate::project::manifest::MANIFEST_FILE;
use semver::Version;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;
use tracing::debug;
use tracing::info;

#[derive(Debug, Clone)]
pub struct TagVersion {
    pub version: Version,
    pub commit: String,
}

// NOTE: Keeps a bare copy of each dependency in .depz/db/<name>.git and reads tags and manifests from it.
pub struct Registry {
    root: PathBuf,
    fetch_allowed: bool,
    prepared: BTreeSet<String>,
    versions: BTreeMap<String, Vec<TagVersion>>,
    manifests: BTreeMap<(String, String), Option<Manifest>>,
}

impl Registry {
    pub fn new(root: PathBuf, fetch_allowed: bool) -> Self {
        Self {
            root,
            fetch_allowed,
            prepared: BTreeSet::new(),
            versions: BTreeMap::new(),
            manifests: BTreeMap::new(),
        }
    }

    pub fn db_path(&self, name: &str) -> PathBuf {
        self.root.join(format!("{}.git", name))
    }

    // NOTE: Creates the cache if needed and fetches the tags once per run (only when fetching is allowed).
    pub fn prepare(&mut self, name: &str, url: &str) -> Result<(), RegistryError> {
        if self.prepared.contains(name) {
            return Ok(());
        }
        let db = self.db_path(name);
        let git_error = |e| RegistryError::Git { name: name.to_string(), source: e };

        if db.exists() && git::config_get(&db, "depz.url").map_err(git_error)?.as_deref() != Some(url) {
            debug!("URL of '{}' changed, recreating its cache", name);
            fs::remove_dir_all(&db).map_err(|e| RegistryError::Cache {
                name: name.to_string(),
                path: db.clone(),
                source: e,
            })?;
        }

        let created = !db.exists();
        if created {
            if !self.fetch_allowed {
                return Err(RegistryError::NotCached { name: name.to_string() });
            }
            fs::create_dir_all(&self.root).map_err(|e| RegistryError::Cache {
                name: name.to_string(),
                path: self.root.clone(),
                source: e,
            })?;
            git::init_bare(&db).map_err(git_error)?;
            git::config_set(&db, "depz.url", url).map_err(git_error)?;
        }

        if self.fetch_allowed {
            if let Err(e) = self.fetch(name, url) {
                if created {
                    let _ = fs::remove_dir_all(&db);
                }
                return Err(e);
            }
        }
        self.prepared.insert(name.to_string());
        Ok(())
    }

    pub fn fetch(&mut self, name: &str, url: &str) -> Result<(), RegistryError> {
        info!("Fetching tags of '{}'", name);
        git::fetch_tags(&self.db_path(name), url).map_err(|e| RegistryError::Fetch {
            name: name.to_string(),
            url: url.to_string(),
            source: e,
        })?;
        self.versions.remove(name);
        Ok(())
    }

    // NOTE: Only tags of the form v<semver> count as versions. The result is sorted from the newest.
    pub fn versions(&mut self, name: &str) -> Result<&[TagVersion], RegistryError> {
        if !self.versions.contains_key(name) {
            let tags = git::list_tags(&self.db_path(name)).map_err(|e| RegistryError::Git { name: name.to_string(), source: e })?;
            let mut versions: Vec<TagVersion> = tags
                .into_iter()
                .filter_map(|tag| {
                    let version = Version::parse(tag.name.strip_prefix('v')?).ok()?;
                    Some(TagVersion { version, commit: tag.commit })
                })
                .collect();
            versions.sort_by(|a, b| b.version.cmp(&a.version));
            self.versions.insert(name.to_string(), versions);
        }
        Ok(&self.versions[name])
    }

    pub fn tag_commit(&mut self, name: &str, version: &Version) -> Result<Option<String>, RegistryError> {
        Ok(self.versions(name)?.iter().find(|v| &v.version == version).map(|v| v.commit.clone()))
    }

    pub fn has_commit(&self, name: &str, commit: &str) -> Result<bool, RegistryError> {
        git::has_commit(&self.db_path(name), commit).map_err(|e| RegistryError::Git { name: name.to_string(), source: e })
    }

    // NOTE: A repository without depz.toml is a package without dependencies.
    pub fn manifest_at(&mut self, name: &str, commit: &str) -> Result<Option<Manifest>, RegistryError> {
        let key = (name.to_string(), commit.to_string());
        if !self.manifests.contains_key(&key) {
            let content = git::read_file(&self.db_path(name), commit, MANIFEST_FILE).map_err(|e| RegistryError::Git { name: name.to_string(), source: e })?;
            let manifest = match content {
                Some(content) => Some(Manifest::parse(&content, &format!("{}:{} of '{}'", commit, MANIFEST_FILE, name)).map_err(|e| RegistryError::Manifest {
                    name: name.to_string(),
                    commit: commit.to_string(),
                    source: e,
                })?),
                None => None,
            };
            self.manifests.insert(key.clone(), manifest);
        }
        Ok(self.manifests[&key].clone())
    }
}
