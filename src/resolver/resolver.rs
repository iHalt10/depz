use super::error::ResolveError;
use crate::project::manifest::DependencySpec;
use crate::project::manifest::Manifest;
use crate::project::manifest::MANIFEST_FILE;
use crate::registry::Registry;
use semver::Version;
use semver::VersionReq;
use std::collections::BTreeMap;
use std::path::PathBuf;

#[derive(Debug, Clone)]
pub enum Source {
    Tag { version: Version, commit: String },
    Local { path: PathBuf },
}

#[derive(Debug, Clone)]
pub struct Resolved {
    pub git: String,
    pub source: Source,
    pub dependencies: BTreeMap<String, DependencySpec>,
}

pub struct Resolution {
    pub packages: BTreeMap<String, Resolved>,
}

#[derive(Debug, Clone)]
struct Requirement {
    from: String,
    req: VersionReq,
}

#[derive(Debug, Clone, Default)]
struct State {
    selected: BTreeMap<String, Resolved>,
    requirements: BTreeMap<String, Vec<Requirement>>,
    urls: BTreeMap<String, String>,
}

#[derive(Debug, Clone)]
struct Conflict {
    package: String,
    requirements: Vec<Requirement>,
    selected: Option<Version>,
    available: Option<Vec<Version>>,
    depth: usize,
}

// NOTE: A small backtracking resolver. Each package gets one version; newer versions are tried first, and preferred (locked) versions before them.
pub struct Resolver<'a> {
    registry: &'a mut Registry,
    root_name: String,
    overrides: &'a BTreeMap<String, PathBuf>,
    preferences: BTreeMap<String, Version>,
    best_conflict: Option<Conflict>,
}

fn describe(name: &str, source: &Source) -> String {
    match source {
        Source::Tag { version, .. } => format!("{} {}", name, version),
        Source::Local { .. } => format!("{} (local)", name),
    }
}

impl<'a> Resolver<'a> {
    pub fn new(registry: &'a mut Registry, root_name: &str, overrides: &'a BTreeMap<String, PathBuf>, preferences: BTreeMap<String, Version>) -> Self {
        Self {
            registry,
            root_name: root_name.to_string(),
            overrides,
            preferences,
            best_conflict: None,
        }
    }

    pub fn resolve(mut self, root: &Manifest) -> Result<Resolution, ResolveError> {
        let mut state = State::default();
        for (name, spec) in &root.dependencies {
            self.add_requirement(&mut state, name, spec, &self.root_name.clone())?;
        }
        match self.solve(state)? {
            Some(state) => Ok(Resolution { packages: state.selected }),
            None => Err(ResolveError::Conflict { report: self.report() }),
        }
    }

    fn solve(&mut self, state: State) -> Result<Option<State>, ResolveError> {
        let Some(name) = state.requirements.keys().find(|n| !state.selected.contains_key(*n)).cloned() else {
            return Ok(Some(state));
        };
        let url = state.urls[&name].clone();

        for source in self.candidates(&state, &name, &url)? {
            let dependencies = self.dependencies_of(&name, &source)?;
            let from = describe(&name, &source);
            let mut next = state.clone();
            next.selected.insert(
                name.clone(),
                Resolved {
                    git: url.clone(),
                    source,
                    dependencies: dependencies.clone(),
                },
            );

            let mut consistent = true;
            for (dep_name, spec) in &dependencies {
                if let Some(conflict) = self.add_requirement(&mut next, dep_name, spec, &from)? {
                    self.record(conflict);
                    consistent = false;
                    break;
                }
            }
            if !consistent {
                continue;
            }
            if let Some(solved) = self.solve(next)? {
                return Ok(Some(solved));
            }
        }
        Ok(None)
    }

    fn candidates(&mut self, state: &State, name: &str, url: &str) -> Result<Vec<Source>, ResolveError> {
        if let Some(path) = self.overrides.get(name) {
            return Ok(vec![Source::Local { path: path.clone() }]);
        }

        self.registry.prepare(name, url)?;
        let requirements = &state.requirements[name];
        let all = self.registry.versions(name)?.to_vec();
        let mut matching: Vec<_> = all.iter().filter(|v| requirements.iter().all(|r| r.req.matches(&v.version))).cloned().collect();

        if matching.is_empty() {
            self.record(Conflict {
                package: name.to_string(),
                requirements: requirements.clone(),
                selected: None,
                available: Some(all.iter().map(|v| v.version.clone()).collect()),
                depth: state.selected.len(),
            });
            return Ok(Vec::new());
        }
        if let Some(preferred) = self.preferences.get(name) {
            if let Some(index) = matching.iter().position(|v| &v.version == preferred) {
                let item = matching.remove(index);
                matching.insert(0, item);
            }
        }
        Ok(matching.into_iter().map(|v| Source::Tag { version: v.version, commit: v.commit }).collect())
    }

    fn dependencies_of(&mut self, name: &str, source: &Source) -> Result<BTreeMap<String, DependencySpec>, ResolveError> {
        let (manifest, version) = match source {
            Source::Tag { version, commit } => (self.registry.manifest_at(name, commit)?, version.to_string()),
            Source::Local { path } => {
                let file = path.join(MANIFEST_FILE);
                let manifest = if file.is_file() {
                    Some(Manifest::load(&file).map_err(|e| ResolveError::Override {
                        name: name.to_string(),
                        path: path.clone(),
                        source: e,
                    })?)
                } else {
                    None
                };
                (manifest, "(local)".to_string())
            }
        };
        let Some(manifest) = manifest else {
            return Ok(BTreeMap::new());
        };
        if manifest.package.name != name {
            return Err(ResolveError::NameMismatch {
                expected: name.to_string(),
                found: manifest.package.name,
                version,
                from: self.root_name.clone(),
            });
        }
        Ok(manifest.dependencies)
    }

    // NOTE: Returns a conflict when the new requirement rejects a version that is already selected.
    fn add_requirement(&mut self, state: &mut State, name: &str, spec: &DependencySpec, from: &str) -> Result<Option<Conflict>, ResolveError> {
        if name == self.root_name {
            return Err(ResolveError::CycleToRoot {
                name: name.to_string(),
                from: from.to_string(),
            });
        }
        match state.urls.get(name) {
            Some(url) if url != &spec.git => {
                return Err(ResolveError::UrlMismatch {
                    name: name.to_string(),
                    first: url.clone(),
                    second: spec.git.clone(),
                    from: from.to_string(),
                })
            }
            Some(_) => {}
            None => {
                state.urls.insert(name.to_string(), spec.git.clone());
            }
        }
        state.requirements.entry(name.to_string()).or_default().push(Requirement {
            from: from.to_string(),
            req: spec.version.clone(),
        });

        if let Some(Resolved {
            source: Source::Tag { version, .. }, ..
        }) = state.selected.get(name)
        {
            if !spec.version.matches(version) {
                return Ok(Some(Conflict {
                    package: name.to_string(),
                    requirements: state.requirements[name].clone(),
                    selected: Some(version.clone()),
                    available: None,
                    depth: state.selected.len(),
                }));
            }
        }
        Ok(None)
    }

    // NOTE: Keeps the conflict found deepest in the search. It is usually the one that explains the failure best.
    fn record(&mut self, conflict: Conflict) {
        if self.best_conflict.as_ref().is_none_or(|best| conflict.depth > best.depth) {
            self.best_conflict = Some(conflict);
        }
    }

    fn report(&self) -> String {
        let Some(conflict) = &self.best_conflict else {
            return "Cannot resolve the dependencies".to_string();
        };
        let mut lines = vec![format!("Cannot resolve '{}'", conflict.package)];
        for requirement in &conflict.requirements {
            lines.push(format!("  {} requires {} \"{}\"", requirement.from, conflict.package, requirement.req));
        }
        if let Some(selected) = &conflict.selected {
            lines.push(format!("  {} {} was selected for another requirement", conflict.package, selected));
        }
        if let Some(available) = &conflict.available {
            if available.is_empty() {
                lines.push(format!("  '{}' has no v<semver> tags", conflict.package));
            } else {
                let list = available.iter().map(|v| v.to_string()).collect::<Vec<_>>().join(", ");
                lines.push(format!("  available versions: {}", list));
            }
        }
        lines.push("  hint: change a version requirement, or release a version that satisfies all of them".to_string());
        lines.join("\n")
    }
}
