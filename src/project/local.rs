use super::error::ProjectError;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::fs;
use std::io::ErrorKind;
use std::path::Path;
use std::path::PathBuf;

pub const LOCAL_FILE: &str = "depz.local.toml";

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LocalConfig {
    #[serde(default, rename = "override")]
    pub overrides: BTreeMap<String, OverrideSpec>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OverrideSpec {
    pub path: PathBuf,
}

impl LocalConfig {
    pub fn load(path: &Path) -> Result<Self, ProjectError> {
        let content = match fs::read_to_string(path) {
            Ok(content) => content,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(ProjectError::Read { path: path.to_path_buf(), source: e }),
        };
        toml::from_str(&content).map_err(|e| ProjectError::Parse {
            origin: path.display().to_string(),
            source: e,
        })
    }
}
