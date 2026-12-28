use super::common;
use crate::app::ExitStatus;
use crate::error::AppError;
use crate::project::Project;
use semver::VersionReq;
use std::collections::BTreeMap;

pub fn run(project: &Project) -> Result<ExitStatus, AppError> {
    let lock = common::load_lock(&project.active_lock_path())?;
    let mut registry = common::registry(project, true);

    // NOTE: Collects the requirements on each package from the project and from the locked packages.
    let mut requirements: BTreeMap<String, Vec<VersionReq>> = BTreeMap::new();
    for (name, spec) in &project.manifest.dependencies {
        requirements.entry(name.clone()).or_default().push(spec.version.clone());
    }
    for package in &lock.packages {
        for (name, spec) in common::locked_dependencies(&mut registry, package)? {
            requirements.entry(name).or_default().push(spec.version);
        }
    }

    let mut rows = vec![["name".to_string(), "locked".to_string(), "compatible".to_string(), "latest".to_string()]];
    for package in &lock.packages {
        let Some(locked) = &package.version else {
            rows.push([package.name.clone(), "local".to_string(), "-".to_string(), "-".to_string()]);
            continue;
        };
        registry.prepare(&package.name, &package.git)?;
        let reqs = requirements.get(&package.name).cloned().unwrap_or_default();
        let versions = registry.versions(&package.name)?;
        let compatible = versions
            .iter()
            .find(|v| reqs.iter().all(|r| r.matches(&v.version)))
            .map(|v| v.version.to_string())
            .unwrap_or_else(|| "-".to_string());
        let latest = versions.first().map(|v| v.version.to_string()).unwrap_or_else(|| "-".to_string());
        rows.push([package.name.clone(), locked.to_string(), compatible, latest]);
    }

    let widths: Vec<usize> = (0..4).map(|i| rows.iter().map(|r| r[i].len()).max().unwrap_or(0)).collect();
    for row in rows {
        println!("{:<w0$}  {:<w1$}  {:<w2$}  {}", row[0], row[1], row[2], row[3], w0 = widths[0], w1 = widths[1], w2 = widths[2]);
    }
    Ok(ExitStatus::Success)
}
