mod common;

use common::locked_version;
use common::Env;
use std::fs;

#[test]
fn single_dependency_picks_newest_matching_version() {
    let env = Env::new();
    env.create_library("a");
    env.release("a", "0.1.0", Some(&env.manifest("a", &[])));
    let commit = env.release("a", "0.1.1", Some(&env.manifest("a", &[])));
    env.release("a", "0.2.0", Some(&env.manifest("a", &[])));
    let project = env.create_project("app", &[("a", "0.1")]);

    assert_eq!(env.depz(&project, &["update"]).code, 0);
    assert_eq!(locked_version(&project, "a").as_deref(), Some("0.1.1"));
    assert!(common::lock_text(&project).contains(&commit));

    assert_eq!(env.depz(&project, &["checkout"]).code, 0);
    assert_eq!(fs::read_to_string(project.join("lib/a/version.txt")).unwrap(), "0.1.1");
    assert_eq!(env.git(&project.join("lib/a"), &["rev-parse", "HEAD"]), commit);
    assert_eq!(env.git(&project.join("lib/a"), &["remote", "get-url", "origin"]), env.url("a"));

    assert_eq!(env.depz(&project, &["check"]).code, 0);
    assert_eq!(env.depz(&project, &["update"]).code, 0, "a second update changes nothing");
}

#[test]
fn transitive_dependencies_are_locked() {
    let env = Env::new();
    env.create_library("a");
    env.create_library("b");
    env.release("a", "0.1.0", Some(&env.manifest("a", &[])));
    env.release("b", "0.1.0", Some(&env.manifest("b", &[("a", "0.1")])));
    let project = env.create_project("app", &[("b", "0.1")]);

    assert_eq!(env.depz(&project, &["update"]).code, 0);
    assert_eq!(locked_version(&project, "a").as_deref(), Some("0.1.0"));
    assert_eq!(locked_version(&project, "b").as_deref(), Some("0.1.0"));

    let tree = env.depz(&project, &["tree"]);
    assert_eq!(tree.code, 0);
    assert!(tree.stdout.contains("b 0.1.0 \"^0.1\""));
    assert!(tree.stdout.contains("a 0.1.0 \"^0.1\""));
}

#[test]
fn diamond_dependencies_are_unified() {
    let env = Env::new();
    for name in ["a", "b", "c"] {
        env.create_library(name);
    }
    for version in ["0.1.0", "0.1.1", "0.1.2"] {
        env.release("a", version, Some(&env.manifest("a", &[])));
    }
    env.release("b", "0.1.0", Some(&env.manifest("b", &[("a", ">=0.1.0, <0.1.2")])));
    env.release("c", "0.1.0", Some(&env.manifest("c", &[("a", "~0.1.1")])));
    let project = env.create_project("app", &[("b", "0.1"), ("c", "0.1")]);

    assert_eq!(env.depz(&project, &["update"]).code, 0);
    assert_eq!(locked_version(&project, "a").as_deref(), Some("0.1.1"));
}

#[test]
fn backtracks_to_an_older_version() {
    let env = Env::new();
    env.create_library("a");
    env.create_library("b");
    env.release("a", "0.1.0", Some(&env.manifest("a", &[])));
    env.release("a", "0.2.0", Some(&env.manifest("a", &[])));
    env.release("b", "0.1.0", Some(&env.manifest("b", &[("a", "0.1")])));
    env.release("b", "0.1.1", Some(&env.manifest("b", &[("a", "0.2")])));
    let project = env.create_project("app", &[("a", "0.1"), ("b", "0.1")]);

    assert_eq!(env.depz(&project, &["update"]).code, 0);
    assert_eq!(locked_version(&project, "a").as_deref(), Some("0.1.0"));
    assert_eq!(locked_version(&project, "b").as_deref(), Some("0.1.0"));
}

#[test]
fn diamond_conflict_is_reported() {
    let env = Env::new();
    for name in ["a", "b", "c"] {
        env.create_library(name);
    }
    env.release("a", "0.1.0", Some(&env.manifest("a", &[])));
    env.release("a", "0.2.0", Some(&env.manifest("a", &[])));
    env.release("b", "0.1.0", Some(&env.manifest("b", &[("a", "0.1")])));
    env.release("c", "0.1.0", Some(&env.manifest("c", &[("a", "0.2")])));
    let project = env.create_project("app", &[("b", "0.1"), ("c", "0.1")]);

    let run = env.depz(&project, &["update"]);
    assert_eq!(run.code, 1);
    assert!(run.stderr.contains("Cannot resolve 'a'"));
    assert!(run.stderr.contains("b 0.1.0 requires a \"^0.1\""));
    assert!(run.stderr.contains("c 0.1.0 requires a \"^0.2\""));
    assert!(!project.join("depz.lock").exists());
}

#[test]
fn update_named_package_keeps_the_others() {
    let env = Env::new();
    for name in ["a", "b", "d"] {
        env.create_library(name);
    }
    env.release("a", "0.1.0", Some(&env.manifest("a", &[])));
    env.release("d", "0.1.0", Some(&env.manifest("d", &[])));
    env.release("b", "0.1.0", Some(&env.manifest("b", &[("d", "0.1")])));
    let project = env.create_project("app", &[("a", "0.1"), ("b", "0.1"), ("d", "0.1")]);
    assert_eq!(env.depz(&project, &["update"]).code, 0);

    env.release("a", "0.1.1", Some(&env.manifest("a", &[])));
    env.release("d", "0.1.1", Some(&env.manifest("d", &[])));
    assert_eq!(env.depz(&project, &["update", "a"]).code, 0);
    assert_eq!(locked_version(&project, "a").as_deref(), Some("0.1.1"));
    assert_eq!(locked_version(&project, "d").as_deref(), Some("0.1.0"));

    env.release("b", "0.1.1", Some(&env.manifest("b", &[("d", "~0.1.1")])));
    let refused = env.depz(&project, &["update", "b"]);
    assert_eq!(refused.code, 1);
    assert!(refused.stderr.contains("Changed d 0.1.0 -> 0.1.1"));
    assert_eq!(locked_version(&project, "b").as_deref(), Some("0.1.0"), "the lock is not written");

    assert_eq!(env.depz(&project, &["update", "b", "--allow-other"]).code, 0);
    assert_eq!(locked_version(&project, "b").as_deref(), Some("0.1.1"));
    assert_eq!(locked_version(&project, "d").as_deref(), Some("0.1.1"));

    assert_eq!(env.depz(&project, &["update", "nothing"]).code, 2);
}

#[test]
fn check_finds_an_edited_manifest() {
    let env = Env::new();
    env.create_library("a");
    env.release("a", "0.1.0", Some(&env.manifest("a", &[])));
    env.release("a", "0.2.0", Some(&env.manifest("a", &[])));
    let project = env.create_project("app", &[("a", "0.1")]);
    assert_eq!(env.depz(&project, &["update"]).code, 0);

    fs::write(project.join("depz.toml"), env.project_manifest("app", &[("a", "0.2")])).unwrap();
    let run = env.depz(&project, &["check"]);
    assert_eq!(run.code, 1);
    assert!(run.stderr.contains("app requires a \"^0.2\", but the lock has 0.1.0"));

    let checkout = env.depz(&project, &["checkout"]);
    assert_eq!(checkout.code, 1);
    assert!(checkout.stderr.contains("does not match"));
}

#[test]
fn check_fetch_finds_a_moved_tag() {
    let env = Env::new();
    env.create_library("a");
    env.release("a", "0.1.0", Some(&env.manifest("a", &[])));
    let project = env.create_project("app", &[("a", "0.1")]);
    assert_eq!(env.depz(&project, &["update"]).code, 0);

    let work = env.path("sources/a");
    fs::write(work.join("version.txt"), "moved").unwrap();
    env.git(&work, &["commit", "--quiet", "-am", "moved"]);
    env.git(&work, &["tag", "-f", "-a", "v0.1.0", "-m", "moved"]);
    env.git(&work, &["push", "--quiet", "-f", "origin", "v0.1.0"]);

    assert_eq!(env.depz(&project, &["check"]).code, 0, "without --fetch the cache still has the old tag");
    let run = env.depz(&project, &["check", "--fetch"]);
    assert_eq!(run.code, 1);
    assert!(run.stderr.contains("tag v0.1.0 of 'a' now points to"));
}

#[test]
fn dependency_without_manifest_has_no_dependencies() {
    let env = Env::new();
    env.create_library("plain");
    env.release("plain", "1.0.0", None);
    let project = env.create_project("app", &[("plain", "1.0")]);

    assert_eq!(env.depz(&project, &["update"]).code, 0);
    assert_eq!(locked_version(&project, "plain").as_deref(), Some("1.0.0"));
    assert_eq!(env.depz(&project, &["checkout"]).code, 0);
    assert_eq!(env.depz(&project, &["check"]).code, 0);
}

#[test]
fn name_mismatch_is_an_error() {
    let env = Env::new();
    env.create_library("a");
    env.release("a", "0.1.0", Some(&env.manifest("other", &[])));
    let project = env.create_project("app", &[("a", "0.1")]);

    let run = env.depz(&project, &["update"]);
    assert_eq!(run.code, 2);
    assert!(run.stderr.contains("names the package 'other'"));
}

#[test]
fn same_name_with_two_urls_is_an_error() {
    let env = Env::new();
    env.create_library("a");
    env.create_library("b");
    env.release("a", "0.1.0", Some(&env.manifest("a", &[])));
    let other_url = format!("file://{}", env.path("remotes/elsewhere/a.git").display());
    env.release(
        "b",
        "0.1.0",
        Some(&format!("[package]\nname = \"b\"\n\n[dependencies]\na = {{ git = \"{}\", version = \"0.1\" }}\n", other_url)),
    );
    let project = env.create_project("app", &[("a", "0.1"), ("b", "0.1")]);

    let run = env.depz(&project, &["update"]);
    assert_eq!(run.code, 2);
    assert!(run.stderr.contains("is referred to by two URLs"));
}

#[test]
fn pre_release_is_chosen_only_when_named() {
    let env = Env::new();
    env.create_library("a");
    env.release("a", "0.1.0", Some(&env.manifest("a", &[])));
    env.release("a", "0.1.1-rc.1", Some(&env.manifest("a", &[])));
    let project = env.create_project("app", &[("a", "0.1")]);

    assert_eq!(env.depz(&project, &["update"]).code, 0);
    assert_eq!(locked_version(&project, "a").as_deref(), Some("0.1.0"));

    fs::write(project.join("depz.toml"), env.project_manifest("app", &[("a", "=0.1.1-rc.1")])).unwrap();
    assert_eq!(env.depz(&project, &["update"]).code, 0);
    assert_eq!(locked_version(&project, "a").as_deref(), Some("0.1.1-rc.1"));
}

#[test]
fn override_links_a_local_work_tree() {
    let env = Env::new();
    env.create_library("a");
    env.create_library("b");
    env.release("a", "0.1.0", Some(&env.manifest("a", &[])));
    env.release("b", "0.1.0", Some(&env.manifest("b", &[])));
    let project = env.create_project("app", &[("a", "0.1")]);
    assert_eq!(env.depz(&project, &["update"]).code, 0);
    assert_eq!(env.depz(&project, &["checkout"]).code, 0);
    let lock_before = common::lock_text(&project);

    // NOTE: The local work tree of a gains a new dependency on b, which is not released yet.
    let work = env.path("sources/a");
    fs::write(work.join("depz.toml"), env.manifest("a", &[("b", "0.1")])).unwrap();
    fs::write(project.join("depz.local.toml"), format!("[override]\na = {{ path = \"{}\" }}\n", work.display())).unwrap();

    assert_eq!(env.depz(&project, &["update"]).code, 0);
    assert_eq!(common::lock_text(&project), lock_before, "depz.lock is unchanged");
    assert!(project.join(".depz/local.lock").exists());

    assert_eq!(env.depz(&project, &["checkout"]).code, 0);
    let link = fs::symlink_metadata(project.join("lib/a")).unwrap();
    assert!(link.file_type().is_symlink());
    assert!(project.join("lib/b/version.txt").exists());

    assert_eq!(env.depz(&project, &["check"]).code, 3);

    fs::remove_file(project.join("depz.local.toml")).unwrap();
    assert_eq!(env.depz(&project, &["check"]).code, 1, "the link remains after the override is removed");
    assert_eq!(env.depz(&project, &["checkout"]).code, 0);
    assert!(!fs::symlink_metadata(project.join("lib/a")).unwrap().file_type().is_symlink());
    let check = env.depz(&project, &["check"]);
    assert_eq!(check.code, 0);
}

#[test]
fn checkout_does_not_overwrite_local_changes() {
    let env = Env::new();
    env.create_library("a");
    env.release("a", "0.1.0", Some(&env.manifest("a", &[])));
    let project = env.create_project("app", &[("a", "0.1")]);
    assert_eq!(env.depz(&project, &["update"]).code, 0);
    assert_eq!(env.depz(&project, &["checkout"]).code, 0);

    env.release("a", "0.1.1", Some(&env.manifest("a", &[])));
    assert_eq!(env.depz(&project, &["update"]).code, 0);
    fs::write(project.join("lib/a/version.txt"), "edited by hand").unwrap();

    let run = env.depz(&project, &["checkout"]);
    assert_eq!(run.code, 1);
    assert!(run.stderr.contains("has local changes"));
    assert_eq!(fs::read_to_string(project.join("lib/a/version.txt")).unwrap(), "edited by hand");

    env.git(&project.join("lib/a"), &["checkout", "--quiet", "--", "version.txt"]);
    assert_eq!(env.depz(&project, &["checkout"]).code, 0);
    assert_eq!(fs::read_to_string(project.join("lib/a/version.txt")).unwrap(), "0.1.1");

    fs::create_dir_all(project.join("lib/handmade")).unwrap();
    let run = env.depz(&project, &["checkout"]);
    assert_eq!(run.code, 0);
    assert!(run.stderr.contains("handmade' is not in the lock"));
}

#[test]
fn checkout_and_check_work_from_the_cache_without_the_remote() {
    let env = Env::new();
    env.create_library("a");
    env.release("a", "0.1.0", Some(&env.manifest("a", &[])));
    let project = env.create_project("app", &[("a", "0.1")]);
    assert_eq!(env.depz(&project, &["update"]).code, 0);

    fs::rename(env.path("remotes/a.git"), env.path("remotes/a.git.away")).unwrap();
    assert_eq!(env.depz(&project, &["checkout"]).code, 0);
    assert_eq!(env.depz(&project, &["check"]).code, 0);
    assert_eq!(env.depz(&project, &["tree"]).code, 0);

    let run = env.depz(&project, &["update"]);
    assert_eq!(run.code, 2);
    assert!(run.stderr.contains("Failed to fetch the tags of 'a'"));
}

#[test]
fn unbounded_requirement_is_warned() {
    let env = Env::new();
    env.create_library("a");
    env.release("a", "0.1.0", Some(&env.manifest("a", &[])));
    let project = env.create_project("app", &[("a", ">=0.1")]);
    assert_eq!(env.depz(&project, &["update"]).code, 0);

    let run = env.depz(&project, &["check"]);
    assert_eq!(run.code, 0);
    assert!(run.stderr.contains("without an upper bound"));
}

#[test]
fn missing_manifest_is_an_error() {
    let env = Env::new();
    let empty = env.path("empty");
    fs::create_dir_all(&empty).unwrap();
    let run = env.depz(&empty, &["check"]);
    assert_eq!(run.code, 2);
    assert!(run.stderr.contains("No depz.toml"));
}

#[test]
fn default_checkout_is_required_and_must_contain_the_name() {
    let env = Env::new();
    env.create_library("a");
    env.release("a", "0.1.0", Some(&env.manifest("a", &[])));
    let project = env.create_project("app", &[("a", "0.1")]);
    let with_workspace = |workspace: &str| fs::write(project.join("depz.toml"), format!("{}\n[workspace]\n{}\n", env.manifest("app", &[("a", "0.1")]), workspace)).unwrap();

    // NOTE: Every command stops when the project's manifest has no default_checkout.
    fs::write(project.join("depz.toml"), env.manifest("app", &[("a", "0.1")])).unwrap();
    for command in ["update", "checkout", "check", "tree"] {
        let run = env.depz(&project, &[command]);
        assert_eq!(run.code, 2, "{}", command);
        assert!(run.stderr.contains("has no default checkout"), "{}", command);
    }

    with_workspace("default_checkout = \"lib\"");
    let run = env.depz(&project, &["update"]);
    assert_eq!(run.code, 2);
    assert!(run.stderr.contains("must contain {name}"));

    with_workspace("checkout_dir = \"lib\"");
    assert_eq!(env.depz(&project, &["update"]).code, 2, "the old key is rejected");

    for outside in ["../elsewhere/{name}", "/tmp/{name}", "./{name}/.."] {
        with_workspace(&format!("default_checkout = \"{}\"", outside));
        let run = env.depz(&project, &["update"]);
        assert_eq!(run.code, 2, "{}", outside);
        assert!(run.stderr.contains("must be a relative path inside the project"), "{}", outside);
    }

    with_workspace("default_checkout = \"third_party/{name}/src\"");
    assert_eq!(env.depz(&project, &["update"]).code, 0);
    assert_eq!(env.depz(&project, &["checkout"]).code, 0);
    assert!(project.join("third_party/a/src/version.txt").exists());
    assert_eq!(env.depz(&project, &["check"]).code, 0);
}

#[test]
fn each_dependency_can_have_its_own_checkout_path() {
    let env = Env::new();
    for name in ["a", "b", "c"] {
        env.create_library(name);
    }
    env.release("a", "0.1.0", Some(&env.manifest("a", &[])));
    env.release("c", "0.1.0", Some(&env.manifest("c", &[])));
    // NOTE: b names a checkout for its dependency a. Only the project decides placement, so this must be ignored.
    let b_manifest = format!(
        "[package]\nname = \"b\"\n\n[dependencies]\na = {{ git = \"{}\", version = \"0.1\", checkout = \"from_b/a\" }}\n",
        env.url("a")
    );
    env.release("b", "0.1.0", Some(&b_manifest));

    let project = env.create_project("app", &[]);
    let write = |c_checkout: &str| {
        let text = format!(
            "[package]\nname = \"app\"\n\n[dependencies]\nb = {{ git = \"{}\", version = \"0.1\" }}\nc = {{ git = \"{}\", version = \"0.1\", checkout = \"{}\" }}\n\n[workspace]\ndefault_checkout = \"lib/{{name}}\"\n",
            env.url("b"),
            env.url("c"),
            c_checkout
        );
        fs::write(project.join("depz.toml"), text).unwrap();
    };

    // NOTE: c has its own place; b and its dependency a go to default_checkout.
    write("docs/vendor/c");
    assert_eq!(env.depz(&project, &["update"]).code, 0);
    assert_eq!(env.depz(&project, &["checkout"]).code, 0);
    assert!(project.join("docs/vendor/c/version.txt").exists());
    assert!(project.join("lib/b/version.txt").exists());
    assert!(project.join("lib/a/version.txt").exists());
    assert!(!project.join("lib/c").exists());
    assert!(!project.join("from_b").exists());
    assert_eq!(env.depz(&project, &["check"]).code, 0);

    // NOTE: Places that overlap are refused.
    write("lib/b/c");
    let run = env.depz(&project, &["checkout"]);
    assert_eq!(run.code, 2);
    assert!(run.stderr.contains("Checkout paths overlap"));

    write("../c");
    let run = env.depz(&project, &["update"]);
    assert_eq!(run.code, 2);
    assert!(run.stderr.contains("must be a relative path inside the project"));

    // NOTE: The lock does not hold places, so moving c does not change it.
    write("docs/vendor/c");
    let lock_before = common::lock_text(&project);
    write("third_party/c");
    assert_eq!(env.depz(&project, &["update"]).code, 0);
    assert_eq!(common::lock_text(&project), lock_before);
    assert_eq!(env.depz(&project, &["checkout"]).code, 0);
    assert!(project.join("third_party/c/version.txt").exists());
}
