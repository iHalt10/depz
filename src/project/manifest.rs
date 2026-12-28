use super::error::ProjectError;
use semver::Op;
use semver::VersionReq;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::path::PathBuf;

pub const MANIFEST_FILE: &str = "depz.toml";

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub package: PackageInfo,
    #[serde(default)]
    pub dependencies: BTreeMap<String, DependencySpec>,
    #[serde(default)]
    pub workspace: WorkspaceConfig,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PackageInfo {
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DependencySpec {
    pub git: String,
    pub version: VersionReq,
    // NOTE: Where to place this package. Read only from the project's own manifest; ignored in the manifests of dependencies.
    #[serde(default)]
    pub checkout: Option<PathBuf>,
}

// NOTE: Only the project's own manifest uses this section, and there default_checkout is required (checked by Project::open). Manifests of dependencies may leave it out.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkspaceConfig {
    pub default_checkout: Option<String>,
}

impl Manifest {
    pub fn load(path: &Path) -> Result<Self, ProjectError> {
        let content = fs::read_to_string(path).map_err(|e| ProjectError::Read { path: path.to_path_buf(), source: e })?;
        Self::parse(&content, &path.display().to_string())
    }

    pub fn parse(content: &str, origin: &str) -> Result<Self, ProjectError> {
        let manifest: Manifest = toml::from_str(content).map_err(|e| ProjectError::Parse {
            origin: origin.to_string(),
            source: e,
        })?;
        validate_name(&manifest.package.name)?;
        for name in manifest.dependencies.keys() {
            validate_name(name)?;
        }
        if manifest.dependencies.contains_key(&manifest.package.name) {
            return Err(ProjectError::SelfDependency { name: manifest.package.name });
        }
        Ok(manifest)
    }
}

// NOTE: Names become directory names under the checkout directory, so keep them simple.
pub fn validate_name(name: &str) -> Result<(), ProjectError> {
    let valid = !name.is_empty() && !name.starts_with('.') && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
    if !valid {
        return Err(ProjectError::InvalidName { name: name.to_string() });
    }
    Ok(())
}

// NOTE: A requirement without an upper bound ("*", ">=0.1") accepts incompatible versions.
pub fn has_upper_bound(req: &VersionReq) -> bool {
    req.comparators.iter().any(|c| matches!(c.op, Op::Exact | Op::Less | Op::LessEq | Op::Tilde | Op::Caret | Op::Wildcard))
}
