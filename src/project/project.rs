use super::error::ProjectError;
use super::local::LocalConfig;
use super::local::LOCAL_FILE;
use super::lock::LOCK_FILE;
use super::manifest::validate_name;
use super::manifest::Manifest;
use super::manifest::MANIFEST_FILE;
use std::collections::BTreeMap;
use std::path::Component;
use std::path::Path;
use std::path::PathBuf;

pub const STATE_DIR: &str = ".depz";

pub const NAME_PLACEHOLDER: &str = "{name}";

pub struct Project {
    pub root: PathBuf,
    pub manifest: Manifest,
    pub overrides: BTreeMap<String, PathBuf>,
    default_checkout: String,
}

impl Project {
    pub fn open(dir: &Path) -> Result<Self, ProjectError> {
        let root = dir.canonicalize().map_err(|e| ProjectError::Directory { dir: dir.to_path_buf(), source: e })?;
        let manifest_path = root.join(MANIFEST_FILE);
        if !manifest_path.is_file() {
            return Err(ProjectError::ManifestNotFound { dir: root });
        }
        let manifest = Manifest::load(&manifest_path)?;
        let default_checkout = Self::validate_checkouts(&manifest, &manifest_path)?;

        let local = LocalConfig::load(&root.join(LOCAL_FILE))?;
        let mut overrides = BTreeMap::new();
        for (name, spec) in local.overrides {
            validate_name(&name)?;
            let path = root.join(&spec.path).canonicalize().map_err(|e| ProjectError::OverridePath {
                name: name.clone(),
                path: spec.path.clone(),
                source: e,
            })?;
            overrides.insert(name, path);
        }

        Ok(Self {
            root,
            manifest,
            overrides,
            default_checkout,
        })
    }

    pub fn name(&self) -> &str {
        &self.manifest.package.name
    }

    pub fn lock_path(&self) -> PathBuf {
        self.root.join(LOCK_FILE)
    }

    pub fn local_lock_path(&self) -> PathBuf {
        self.root.join(STATE_DIR).join("local.lock")
    }

    pub fn db_dir(&self) -> PathBuf {
        self.root.join(STATE_DIR).join("db")
    }

    // NOTE: A direct dependency's checkout wins. Otherwise default_checkout with {name} replaced. Only the project's own manifest decides this.
    pub fn checkout_path(&self, name: &str) -> PathBuf {
        match self.manifest.dependencies.get(name).and_then(|spec| spec.checkout.as_ref()) {
            Some(path) => self.root.join(path),
            None => self.root.join(self.default_checkout.replace(NAME_PLACEHOLDER, name)),
        }
    }

    // NOTE: Decides where every package goes and refuses places that overlap.
    pub fn checkout_plan(&self, names: &[String]) -> Result<BTreeMap<String, PathBuf>, ProjectError> {
        let plan: BTreeMap<String, PathBuf> = names.iter().map(|name| (name.clone(), self.checkout_path(name))).collect();
        for (first, first_path) in &plan {
            for (second, second_path) in &plan {
                if first < second && (first_path.starts_with(second_path) || second_path.starts_with(first_path)) {
                    return Err(ProjectError::CheckoutOverlap {
                        first: first.clone(),
                        first_path: first_path.clone(),
                        second: second.clone(),
                        second_path: second_path.clone(),
                    });
                }
            }
        }
        Ok(plan)
    }

    // NOTE: When default_checkout ends with /{name}, the directory above it holds the packages, and checkout reports entries there that are not planned.
    pub fn default_checkout_parent(&self) -> Option<PathBuf> {
        let parent = self.default_checkout.strip_suffix(NAME_PLACEHOLDER)?.strip_suffix('/')?;
        if parent.contains(NAME_PLACEHOLDER) {
            return None;
        }
        Some(self.root.join(parent))
    }

    // NOTE: default_checkout is required and must contain {name}. Every checkout path must stay inside the project.
    fn validate_checkouts(manifest: &Manifest, manifest_path: &Path) -> Result<String, ProjectError> {
        let Some(default_checkout) = manifest.workspace.default_checkout.clone() else {
            return Err(ProjectError::DefaultCheckoutMissing {
                manifest: manifest_path.to_path_buf(),
            });
        };
        if !default_checkout.contains(NAME_PLACEHOLDER) {
            return Err(ProjectError::DefaultCheckoutWithoutName { value: default_checkout });
        }
        check_inside(Path::new(&default_checkout.replace(NAME_PLACEHOLDER, "name")), &default_checkout)?;
        for spec in manifest.dependencies.values() {
            if let Some(path) = &spec.checkout {
                check_inside(path, &path.display().to_string())?;
            }
        }
        Ok(default_checkout)
    }

    pub fn has_overrides(&self) -> bool {
        !self.overrides.is_empty()
    }

    // NOTE: While overrides are active, checkout and tree use .depz/local.lock, so depz.lock never holds local paths.
    pub fn active_lock_path(&self) -> PathBuf {
        if self.has_overrides() {
            self.local_lock_path()
        } else {
            self.lock_path()
        }
    }
}

// NOTE: Accepts only a relative path inside the project, so that checkout never writes outside it.
fn check_inside(path: &Path, shown: &str) -> Result<(), ProjectError> {
    let relative = path.components().all(|c| matches!(c, Component::Normal(_) | Component::CurDir)) && path.components().any(|c| matches!(c, Component::Normal(_)));
    if !relative {
        return Err(ProjectError::CheckoutOutside { path: shown.to_string() });
    }
    Ok(())
}
