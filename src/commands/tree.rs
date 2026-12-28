use super::common;
use crate::app::ExitStatus;
use crate::error::AppError;
use crate::project::lock::Lockfile;
use crate::project::manifest::DependencySpec;
use crate::project::Project;
use crate::registry::Registry;
use std::collections::BTreeMap;
use std::collections::BTreeSet;

pub fn run(project: &Project) -> Result<ExitStatus, AppError> {
    let lock = common::load_lock(&project.active_lock_path())?;
    let mut registry = common::registry(project, false);

    let mut lines = vec![project.name().to_string()];
    let mut shown = BTreeSet::new();
    print_children(&mut registry, &lock, &project.manifest.dependencies, "", &mut shown, &mut lines)?;
    for line in lines {
        println!("{}", line);
    }
    Ok(ExitStatus::Success)
}

// NOTE: A package that was already shown is marked with (*) and not expanded again, as cargo tree does.
fn print_children(
    registry: &mut Registry,
    lock: &Lockfile,
    dependencies: &BTreeMap<String, DependencySpec>,
    prefix: &str,
    shown: &mut BTreeSet<String>,
    lines: &mut Vec<String>,
) -> Result<(), AppError> {
    let count = dependencies.len();
    for (index, (name, spec)) in dependencies.iter().enumerate() {
        let last = index + 1 == count;
        let branch = if last { "└── " } else { "├── " };
        let Some(locked) = lock.find(name) else {
            lines.push(format!("{}{}{} \"{}\" (not in the lock)", prefix, branch, name, spec.version));
            continue;
        };
        let repeated = !shown.insert(name.clone());
        lines.push(format!("{}{}{} \"{}\"{}", prefix, branch, locked.describe(), spec.version, if repeated { " (*)" } else { "" }));
        if !repeated {
            let children = common::locked_dependencies(registry, locked)?;
            let child_prefix = format!("{}{}", prefix, if last { "    " } else { "│   " });
            print_children(registry, lock, &children, &child_prefix, shown, lines)?;
        }
    }
    Ok(())
}
