use super::error::GitError;
use std::env;
use std::ffi::OsStr;
use std::path::Path;
use std::process::Command;
use std::process::Stdio;

pub struct Tag {
    pub name: String,
    pub commit: String,
}

// NOTE: depz calls the git command instead of libgit2, so that ssh keys and ~/.ssh/config work as they do for git itself.
fn git<I, S>(repo: Option<&Path>, args: I) -> Result<String, GitError>
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    let args: Vec<S> = args.into_iter().collect();
    let command = args.iter().map(|a| a.as_ref().to_string_lossy().into_owned()).collect::<Vec<_>>().join(" ");

    let mut cmd = Command::new("git");
    if let Some(repo) = repo {
        cmd.arg("-C").arg(repo);
    }
    cmd.args(&args);
    cmd.stdin(Stdio::null());
    // NOTE: Fail instead of waiting for a password or a host key confirmation.
    cmd.env("GIT_TERMINAL_PROMPT", "0");
    if env::var_os("GIT_SSH_COMMAND").is_none() && env::var_os("GIT_SSH").is_none() {
        cmd.env("GIT_SSH_COMMAND", "ssh -o BatchMode=yes");
    }

    let output = cmd.output().map_err(|e| GitError::Spawn { command: command.clone(), source: e })?;
    if !output.status.success() {
        return Err(GitError::Failed {
            command,
            code: output.status.code(),
            stderr: String::from_utf8_lossy(&output.stderr).trim().to_string(),
        });
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

// NOTE: Treats a failed git command as "no" and passes other errors (git not found) through.
fn succeeds<I, S>(repo: Option<&Path>, args: I) -> Result<bool, GitError>
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    match git(repo, args) {
        Ok(_) => Ok(true),
        Err(GitError::Failed { .. }) => Ok(false),
        Err(e) => Err(e),
    }
}

pub fn init_bare(dir: &Path) -> Result<(), GitError> {
    git(None, [OsStr::new("init"), OsStr::new("--quiet"), OsStr::new("--bare"), dir.as_os_str()])?;
    Ok(())
}

pub fn fetch_tags(repo: &Path, url: &str) -> Result<(), GitError> {
    git(Some(repo), ["fetch", "--quiet", "--force", "--prune", "--no-tags", url, "+refs/tags/*:refs/tags/*"])?;
    Ok(())
}

// NOTE: For an annotated tag, the commit is the peeled object (%(*objectname)).
pub fn list_tags(repo: &Path) -> Result<Vec<Tag>, GitError> {
    let output = git(Some(repo), ["for-each-ref", "--format=%(refname:strip=2) %(objectname) %(*objectname)", "refs/tags"])?;
    let tags = output
        .lines()
        .filter_map(|line| {
            let mut fields = line.split_whitespace();
            let name = fields.next()?;
            let object = fields.next()?;
            let commit = fields.next().unwrap_or(object);
            Some(Tag {
                name: name.to_string(),
                commit: commit.to_string(),
            })
        })
        .collect();
    Ok(tags)
}

pub fn has_commit(repo: &Path, commit: &str) -> Result<bool, GitError> {
    succeeds(Some(repo), ["cat-file", "-e", &format!("{}^{{commit}}", commit)])
}

pub fn read_file(repo: &Path, commit: &str, path: &str) -> Result<Option<String>, GitError> {
    let object = format!("{}:{}", commit, path);
    if !succeeds(Some(repo), ["cat-file", "-e", &object])? {
        return Ok(None);
    }
    Ok(Some(git(Some(repo), ["show", &object])?))
}

pub fn clone_local(source: &Path, destination: &Path) -> Result<(), GitError> {
    git(
        None,
        [OsStr::new("clone"), OsStr::new("--quiet"), OsStr::new("--no-checkout"), source.as_os_str(), destination.as_os_str()],
    )?;
    Ok(())
}

pub fn checkout_detach(repo: &Path, commit: &str) -> Result<(), GitError> {
    git(Some(repo), ["checkout", "--quiet", "--detach", commit])?;
    Ok(())
}

pub fn set_origin(repo: &Path, url: &str) -> Result<(), GitError> {
    git(Some(repo), ["remote", "set-url", "origin", url])?;
    Ok(())
}

pub fn head(repo: &Path) -> Result<String, GitError> {
    Ok(git(Some(repo), ["rev-parse", "HEAD"])?.trim().to_string())
}

pub fn is_dirty(repo: &Path) -> Result<bool, GitError> {
    Ok(!git(Some(repo), ["status", "--porcelain", "--untracked-files=all"])?.trim().is_empty())
}

// NOTE: Checks that the directory is the top of its own repository, not a subdirectory of the project's repository.
pub fn is_repository_root(dir: &Path) -> Result<bool, GitError> {
    match git(Some(dir), ["rev-parse", "--show-toplevel"]) {
        Ok(top) => Ok(Path::new(top.trim()).canonicalize().ok() == dir.canonicalize().ok()),
        Err(GitError::Failed { .. }) => Ok(false),
        Err(e) => Err(e),
    }
}

pub fn config_get(repo: &Path, key: &str) -> Result<Option<String>, GitError> {
    match git(Some(repo), ["config", "--get", key]) {
        Ok(value) => Ok(Some(value.trim().to_string())),
        Err(GitError::Failed { .. }) => Ok(None),
        Err(e) => Err(e),
    }
}

pub fn config_set(repo: &Path, key: &str, value: &str) -> Result<(), GitError> {
    git(Some(repo), ["config", key, value])?;
    Ok(())
}
