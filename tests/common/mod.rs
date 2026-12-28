#![allow(dead_code)]

use std::fs;
use std::path::Path;
use std::path::PathBuf;
use std::process::Command;
use std::process::Output;
use tempfile::TempDir;

// NOTE: Builds libraries as bare repositories with v<semver> tags in a temporary directory, and runs the depz binary against them.
pub struct Env {
    pub dir: TempDir,
}

pub struct Run {
    pub code: i32,
    pub stdout: String,
    pub stderr: String,
}

// NOTE: Keeps the user's git configuration (insteadOf, signing, hooks) out of the tests.
fn isolate(cmd: &mut Command) {
    cmd.env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_AUTHOR_NAME", "test")
        .env("GIT_AUTHOR_EMAIL", "test@example.invalid")
        .env("GIT_COMMITTER_NAME", "test")
        .env("GIT_COMMITTER_EMAIL", "test@example.invalid");
}

impl Env {
    pub fn new() -> Self {
        Self {
            dir: TempDir::new().expect("tempdir"),
        }
    }

    pub fn path(&self, relative: &str) -> PathBuf {
        self.dir.path().join(relative)
    }

    pub fn git(&self, cwd: &Path, args: &[&str]) -> String {
        let mut cmd = Command::new("git");
        cmd.current_dir(cwd).args(args);
        isolate(&mut cmd);
        let output = cmd.output().expect("git");
        assert!(output.status.success(), "git {:?} failed: {}", args, String::from_utf8_lossy(&output.stderr));
        String::from_utf8_lossy(&output.stdout).trim().to_string()
    }

    pub fn url(&self, name: &str) -> String {
        format!("file://{}", self.path(&format!("remotes/{}.git", name)).display())
    }

    // NOTE: Creates the bare repository and a work tree that pushes to it.
    pub fn create_library(&self, name: &str) {
        let bare = self.path(&format!("remotes/{}.git", name));
        let work = self.path(&format!("sources/{}", name));
        fs::create_dir_all(&bare).unwrap();
        fs::create_dir_all(&work).unwrap();
        self.git(&bare, &["init", "--quiet", "--bare"]);
        self.git(&work, &["-c", "init.defaultBranch=main", "init", "--quiet"]);
        self.git(&work, &["remote", "add", "origin", &self.url(name)]);
    }

    // NOTE: Commits the manifest (or no manifest) and a file that changes every release, then tags and pushes.
    pub fn release(&self, name: &str, version: &str, manifest: Option<&str>) -> String {
        let work = self.path(&format!("sources/{}", name));
        let manifest_path = work.join("depz.toml");
        match manifest {
            Some(content) => fs::write(&manifest_path, content).unwrap(),
            None => {
                let _ = fs::remove_file(&manifest_path);
            }
        }
        fs::write(work.join("version.txt"), version).unwrap();
        self.git(&work, &["add", "-A"]);
        self.git(&work, &["commit", "--quiet", "-m", &format!("release {}", version)]);
        self.git(&work, &["tag", "-a", &format!("v{}", version), "-m", version]);
        self.git(&work, &["push", "--quiet", "origin", "HEAD:refs/heads/main", "--tags"]);
        self.git(&work, &["rev-parse", "HEAD"])
    }

    pub fn manifest(&self, name: &str, dependencies: &[(&str, &str)]) -> String {
        let mut text = format!("[package]\nname = \"{}\"\n\n[dependencies]\n", name);
        for (dep, req) in dependencies {
            text.push_str(&format!("{} = {{ git = \"{}\", version = \"{}\" }}\n", dep, self.url(dep), req));
        }
        text
    }

    pub fn project_manifest(&self, name: &str, dependencies: &[(&str, &str)]) -> String {
        format!("{}\n[workspace]\ndefault_checkout = \"lib/{{name}}\"\n", self.manifest(name, dependencies))
    }

    pub fn create_project(&self, name: &str, dependencies: &[(&str, &str)]) -> PathBuf {
        let root = self.path(&format!("projects/{}", name));
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("depz.toml"), self.project_manifest(name, dependencies)).unwrap();
        root
    }

    pub fn depz(&self, project: &Path, args: &[&str]) -> Run {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_depz"));
        cmd.arg("-C").arg(project).args(args);
        isolate(&mut cmd);
        let output: Output = cmd.output().expect("depz");
        let run = Run {
            code: output.status.code().unwrap_or(-1),
            stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        };
        eprintln!("$ depz {}\n[exit {}]\n{}{}", args.join(" "), run.code, run.stdout, run.stderr);
        run
    }
}

pub fn lock_text(project: &Path) -> String {
    fs::read_to_string(project.join("depz.lock")).unwrap()
}

pub fn locked_version(project: &Path, name: &str) -> Option<String> {
    let text = lock_text(project);
    let block = text.split("[[package]]").find(|b| b.contains(&format!("name = \"{}\"", name)))?;
    let line = block.lines().find(|l| l.starts_with("version = "))?;
    Some(line.trim_start_matches("version = ").trim_matches('"').to_string())
}
