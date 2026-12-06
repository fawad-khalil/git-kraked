//! Tags: listing, checking out, creating, deleting and pushing them.
//!
//! Creating runs `git tag`, so an annotated tag is signed when `tag.gpgSign` is set and
//! uses the same name and email as the user's own `git`. Pushing and deleting on a remote
//! run `git push`, like the rest of the sync operations.

use std::path::Path;

use git2::{ObjectType, Reference, Repository};
use serde::Serialize;

use crate::branches::checkout_safely;
use crate::sync::{classify, git, git_command, spawn_error};
use crate::{Error, Result, discover, lossy};

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Tag {
    pub name: String,
    /// The commit the tag points at.
    pub target: String,
    /// An annotated tag's message summary; `None` for a lightweight tag.
    pub message: Option<String>,
    /// The tagged commit's time, in seconds since the epoch.
    pub time: i64,
}

/// Every tag that points at a commit, newest commit first.
pub fn list_tags(path: impl AsRef<Path>) -> Result<Vec<Tag>> {
    let repo = discover(path.as_ref())?;
    let mut tags = Vec::new();
    for reference in repo.references_glob("refs/tags/*")? {
        let reference = reference?;
        // Tags of trees or blobs exist but can't be checked out; skip them.
        let Ok(commit) = reference.peel_to_commit() else { continue };
        let name = lossy(reference.name_bytes());
        let message = reference
            .peel(ObjectType::Tag)
            .ok()
            .and_then(|o| o.into_tag().ok())
            .and_then(|t| t.message_bytes().map(|m| lossy(m).lines().next().unwrap_or("").trim().to_owned()))
            .filter(|m| !m.is_empty());
        tags.push(Tag {
            name: name.strip_prefix("refs/tags/").unwrap_or(&name).to_owned(),
            target: commit.id().to_string(),
            message,
            time: commit.time().seconds(),
        });
    }
    tags.sort_by(|a, b| b.time.cmp(&a.time).then_with(|| b.name.cmp(&a.name)));
    Ok(tags)
}

/// Checks out the commit `name` tags, leaving HEAD detached as `git checkout <tag>` does.
/// Refuses if uncommitted changes would be overwritten.
pub fn checkout_tag(path: impl AsRef<Path>, name: &str) -> Result<()> {
    let repo = discover(path.as_ref())?;
    let commit = repo.find_reference(&format!("refs/tags/{name}"))?.peel_to_commit()?;
    checkout_safely(&repo, commit.as_object(), name)?;
    repo.set_head_detached(commit.id())?;
    Ok(())
}

/// Creates the tag `name` on `target` (a commit id or any revision; HEAD when `None`).
/// With a non-empty `message` it's an annotated tag, otherwise a lightweight one.
pub fn create_tag(path: impl AsRef<Path>, name: &str, target: Option<&str>, message: Option<&str>) -> Result<()> {
    let repo = discover(path.as_ref())?;
    let name = name.trim();
    check_new_name(&repo, name)?;
    let commit = repo
        .revparse_single(target.unwrap_or("HEAD"))
        .and_then(|o| o.peel_to_commit())
        .map_err(|_| match target {
            None => git2::Error::from_str("there are no commits to tag yet"),
            Some(t) => git2::Error::from_str(&format!("there's no commit {t} to tag")),
        })?;
    let id = commit.id().to_string();
    match message.map(str::trim).filter(|m| !m.is_empty()) {
        Some(message) => git(&repo, &["tag", "-a", "-m", message, name, &id])?,
        None => git(&repo, &["tag", name, &id])?,
    };
    Ok(())
}

fn check_new_name(repo: &Repository, name: &str) -> Result<()> {
    if name.is_empty() {
        return Err(git2::Error::from_str("give the tag a name, e.g. v1.0.0").into());
    }
    // Git itself refuses tag names that look like options.
    if name.starts_with('-') || !Reference::is_valid_name(&format!("refs/tags/{name}")) {
        return Err(git2::Error::from_str(&format!(
            "\"{name}\" can't be a tag name; use letters, digits, dots, dashes and slashes, without spaces"
        ))
        .into());
    }
    if repo.find_reference(&format!("refs/tags/{name}")).is_ok() {
        return Err(git2::Error::from_str(&format!("there's already a tag called {name}")).into());
    }
    Ok(())
}

/// Deletes the tag `name` from this repository only, like `git tag -d`.
pub fn delete_tag(path: impl AsRef<Path>, name: &str) -> Result<()> {
    let repo = discover(path.as_ref())?;
    repo.tag_delete(name).map_err(|e| match e.code() {
        git2::ErrorCode::NotFound => git2::Error::from_str(&format!("there's no tag called {name}")),
        _ => e,
    })?;
    Ok(())
}

/// Pushes the tag `name` to `remote`. Refuses to replace a different tag of the same name
/// there.
pub fn push_tag(path: impl AsRef<Path>, name: &str, remote: &str) -> Result<String> {
    let repo = discover(path.as_ref())?;
    repo.find_reference(&format!("refs/tags/{name}"))
        .map_err(|_| git2::Error::from_str(&format!("there's no tag called {name}")))?;
    let refspec = format!("refs/tags/{name}:refs/tags/{name}");
    push(&repo, remote, &[&refspec]).map_err(|e| match e {
        PushError::Rejected(_) => git2::Error::from_str(&format!(
            "{remote} already has a different tag called {name}. Delete it there first, or give \
             this tag another name."
        ))
        .into(),
        PushError::Other(e) => e,
    })
}

/// Pushes every tag to `remote`, like `git push --tags`. Tags the remote already has with
/// a different commit are left alone there.
pub fn push_all_tags(path: impl AsRef<Path>, remote: &str) -> Result<String> {
    let repo = discover(path.as_ref())?;
    push(&repo, remote, &["--tags"]).map_err(|e| match e {
        PushError::Rejected(detail) => git2::Error::from_str(&format!(
            "Some tags weren't pushed because {remote} already has different tags with the same \
             names. The others were pushed.\n\n{detail}"
        ))
        .into(),
        PushError::Other(e) => e,
    })
}

/// Deletes the tag `name` from `remote`; the local tag, if any, stays.
pub fn delete_remote_tag(path: impl AsRef<Path>, name: &str, remote: &str) -> Result<String> {
    let repo = discover(path.as_ref())?;
    let refspec = format!(":refs/tags/{name}");
    // A tag the remote doesn't have counts as deleted: git only warns about it.
    push(&repo, remote, &[&refspec]).map_err(|e| match e {
        PushError::Rejected(detail) => git2::Error::from_str(&detail).into(),
        PushError::Other(e) => e,
    })
}

enum PushError {
    /// The remote refused to replace a tag it already has; git's own message.
    Rejected(String),
    Other(Error),
}

/// Runs `git push <remote> <args>`.
fn push(repo: &Repository, remote: &str, args: &[&str]) -> std::result::Result<String, PushError> {
    if repo.remotes().map_err(|e| PushError::Other(e.into()))?.is_empty() {
        return Err(PushError::Other(Error::NoRemote));
    }
    if repo.find_remote(remote).is_err() {
        return Err(PushError::Other(
            git2::Error::from_str(&format!("there's no remote called {remote}")).into(),
        ));
    }
    let dir = repo.workdir().unwrap_or_else(|| repo.path());
    let mut full = vec!["push", "--porcelain", remote];
    full.extend_from_slice(args);
    let output = git_command(dir, &full).output().map_err(|e| PushError::Other(spawn_error(e)))?;
    let stdout = lossy(&output.stdout);
    let stderr = lossy(&output.stderr);
    if output.status.success() {
        return Ok(format!("{stdout}{stderr}").trim().to_owned());
    }
    // --porcelain puts each ref's result on stdout, e.g. "!\trefs/tags/v1:refs/tags/v1\t[rejected] (already exists)".
    if stdout.contains("already exists") || stderr.contains("already exists") {
        Err(PushError::Rejected(format!("{stdout}{stderr}").trim().to_owned()))
    } else {
        Err(PushError::Other(classify(&format!("{stderr}{stdout}"))))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::changes;
    use git2::Repository;
    use std::fs;
    use tempfile::TempDir;

    fn commit(dir: &Path, content: &str, message: &str) -> String {
        fs::write(dir.join("a.txt"), content).unwrap();
        changes::stage_files(dir, &["a.txt".to_owned()]).unwrap();
        changes::commit(dir, message, false).unwrap()
    }

    fn setup() -> (TempDir, Repository) {
        let dir = TempDir::new().unwrap();
        let repo = Repository::init(dir.path()).unwrap();
        let mut config = repo.config().unwrap();
        config.set_str("user.name", "Ada").unwrap();
        config.set_str("user.email", "ada@example.com").unwrap();
        // Keep checkouts byte-for-byte: Git for Windows turns on autocrlf system-wide.
        config.set_bool("core.autocrlf", false).unwrap();
        (dir, repo)
    }

    #[test]
    fn lists_lightweight_and_annotated_tags() {
        let (dir, repo) = setup();
        let first = commit(dir.path(), "1\n", "one");
        let obj = repo.revparse_single(&first).unwrap();
        repo.tag_lightweight("v1", &obj, false).unwrap();
        let second = commit(dir.path(), "2\n", "two");
        let obj = repo.revparse_single(&second).unwrap();
        let sig = repo.signature().unwrap();
        repo.tag("v2", &obj, &sig, "Second release\n\nDetails", false).unwrap();

        let tags = list_tags(dir.path()).unwrap();
        let names: Vec<_> = tags.iter().map(|t| t.name.as_str()).collect();
        assert!(names.contains(&"v1") && names.contains(&"v2"));
        let v2 = tags.iter().find(|t| t.name == "v2").unwrap();
        assert_eq!(v2.target, second);
        assert_eq!(v2.message.as_deref(), Some("Second release"));
        assert_eq!(tags.iter().find(|t| t.name == "v1").unwrap().message, None);
    }

    #[test]
    fn checkout_detaches_head_at_the_tag() {
        let (dir, repo) = setup();
        let first = commit(dir.path(), "1\n", "one");
        repo.tag_lightweight("v1", &repo.revparse_single(&first).unwrap(), false).unwrap();
        commit(dir.path(), "2\n", "two");

        checkout_tag(dir.path(), "v1").unwrap();
        assert!(repo.head_detached().unwrap());
        assert_eq!(repo.head().unwrap().target().unwrap().to_string(), first);
        assert_eq!(fs::read_to_string(dir.path().join("a.txt")).unwrap(), "1\n");
    }

    #[test]
    fn checkout_refuses_to_overwrite_changes() {
        let (dir, repo) = setup();
        let first = commit(dir.path(), "1\n", "one");
        repo.tag_lightweight("v1", &repo.revparse_single(&first).unwrap(), false).unwrap();
        commit(dir.path(), "2\n", "two");
        fs::write(dir.path().join("a.txt"), "mine\n").unwrap();

        let err = checkout_tag(dir.path(), "v1").unwrap_err().to_string();
        assert!(err.contains("uncommitted changes"), "{err}");
        assert!(!repo.head_detached().unwrap());
    }

    fn run(dir: &Path, args: &[&str]) -> String {
        let out = std::process::Command::new("git").args(args).current_dir(dir).output().unwrap();
        assert!(out.status.success(), "git {args:?}: {}", lossy(&out.stderr));
        lossy(&out.stdout).trim().to_owned()
    }

    /// A repository with one commit and a bare `origin` it has been pushed to.
    fn with_remote() -> (TempDir, TempDir, Repository) {
        let (dir, repo) = setup();
        commit(dir.path(), "1\n", "one");
        let remote = TempDir::new().unwrap();
        run(remote.path(), &["init", "-q", "--bare"]);
        repo.remote("origin", remote.path().to_str().unwrap()).unwrap();
        (dir, remote, repo)
    }

    fn remote_tags(remote: &Path) -> String {
        run(remote, &["tag", "--list"])
    }

    #[test]
    fn creates_lightweight_and_annotated_tags() {
        let (dir, _) = setup();
        let first = commit(dir.path(), "1\n", "one");
        let second = commit(dir.path(), "2\n", "two");

        create_tag(dir.path(), " v1 ", Some(&first), None).unwrap();
        create_tag(dir.path(), "v2", None, Some("  Second release  ")).unwrap();
        create_tag(dir.path(), "v2-light", None, Some("   ")).unwrap();

        let tags = list_tags(dir.path()).unwrap();
        let find = |n: &str| tags.iter().find(|t| t.name == n).unwrap().clone();
        assert_eq!(find("v1").target, first);
        assert_eq!(find("v1").message, None);
        assert_eq!(find("v2").target, second);
        assert_eq!(find("v2").message.as_deref(), Some("Second release"));
        assert_eq!(find("v2-light").message, None);
    }

    #[test]
    fn create_refuses_bad_or_taken_names() {
        let (dir, _) = setup();
        commit(dir.path(), "1\n", "one");
        create_tag(dir.path(), "v1", None, None).unwrap();
        let taken = create_tag(dir.path(), "v1", None, None).unwrap_err().to_string();
        assert!(taken.contains("already a tag"), "{taken}");
        for bad in ["", "two words", "-x", "a..b", "v1.lock"] {
            assert!(create_tag(dir.path(), bad, None, None).is_err(), "{bad:?} was accepted");
        }
        let missing = create_tag(dir.path(), "v2", Some("nope"), None).unwrap_err().to_string();
        assert!(missing.contains("no commit nope"), "{missing}");
    }

    #[test]
    fn create_in_an_empty_repository_explains() {
        let (dir, _) = setup();
        let err = create_tag(dir.path(), "v1", None, None).unwrap_err().to_string();
        assert!(err.contains("no commits"), "{err}");
    }

    #[test]
    fn deletes_a_tag() {
        let (dir, repo) = setup();
        commit(dir.path(), "1\n", "one");
        create_tag(dir.path(), "v1", None, Some("annotated")).unwrap();
        delete_tag(dir.path(), "v1").unwrap();
        assert!(repo.find_reference("refs/tags/v1").is_err());
        assert!(delete_tag(dir.path(), "v1").unwrap_err().to_string().contains("no tag called v1"));
    }

    #[test]
    fn pushes_and_deletes_tags_on_a_remote() {
        let (dir, remote, _) = with_remote();
        create_tag(dir.path(), "v1", None, Some("first")).unwrap();
        create_tag(dir.path(), "v2", None, None).unwrap();

        push_tag(dir.path(), "v1", "origin").unwrap();
        assert_eq!(remote_tags(remote.path()), "v1");

        push_all_tags(dir.path(), "origin").unwrap();
        assert_eq!(remote_tags(remote.path()), "v1\nv2");

        delete_remote_tag(dir.path(), "v1", "origin").unwrap();
        assert_eq!(remote_tags(remote.path()), "v2");
        // The local tag stays.
        assert!(list_tags(dir.path()).unwrap().iter().any(|t| t.name == "v1"));
    }

    #[test]
    fn push_refuses_to_replace_a_different_remote_tag() {
        let (dir, remote, _) = with_remote();
        create_tag(dir.path(), "v1", None, None).unwrap();
        push_tag(dir.path(), "v1", "origin").unwrap();
        delete_tag(dir.path(), "v1").unwrap();
        commit(dir.path(), "2\n", "two");
        create_tag(dir.path(), "v1", None, None).unwrap();

        let err = push_tag(dir.path(), "v1", "origin").unwrap_err().to_string();
        assert!(err.contains("origin already has a different tag called v1"), "{err}");
        let err = push_all_tags(dir.path(), "origin").unwrap_err().to_string();
        assert!(err.contains("weren't pushed"), "{err}");
        // Pushing the same tag again is fine.
        delete_tag(dir.path(), "v1").unwrap();
        run(dir.path(), &["fetch", "-q", "origin", "refs/tags/v1:refs/tags/v1"]);
        push_tag(dir.path(), "v1", "origin").unwrap();
        assert_eq!(remote_tags(remote.path()), "v1");
    }

    #[test]
    fn remote_errors_are_explained() {
        let (dir, _) = setup();
        commit(dir.path(), "1\n", "one");
        create_tag(dir.path(), "v1", None, None).unwrap();
        assert!(matches!(push_tag(dir.path(), "v1", "origin"), Err(Error::NoRemote)));
        assert!(push_tag(dir.path(), "v9", "origin").unwrap_err().to_string().contains("no tag called v9"));

        let (dir, _remote, _) = with_remote();
        create_tag(dir.path(), "v1", None, None).unwrap();
        let err = push_tag(dir.path(), "v1", "upstream").unwrap_err().to_string();
        assert!(err.contains("no remote called upstream"), "{err}");
        // Deleting a tag the remote doesn't have isn't an error.
        delete_remote_tag(dir.path(), "v1", "origin").unwrap();
    }
}
