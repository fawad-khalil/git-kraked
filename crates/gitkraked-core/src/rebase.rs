//! Rebases that stop on conflicts. Pull with rebase (and rebase pull-from) run `git rebase`;
//! when a commit conflicts, the rebase stays in progress so the user can resolve the files,
//! then continue, skip that commit, or abort. Runs `git`, which owns the rebase's state.

use std::path::Path;

use git2::{BranchType, Repository, RepositoryState};
use serde::Serialize;

use crate::sync::git;
use crate::{CommitInfo, Error, Result, commit_info, discover, lossy};

/// Where a stopped rebase is up to.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RebaseProgress {
    /// The branch being rebased; `None` when a detached HEAD is.
    pub branch: Option<String>,
    /// What the commits are being replayed onto: a branch pointing there, else a short id.
    pub onto: Option<String>,
    /// The commit being replayed (1-based) and how many there are in all.
    pub step: usize,
    pub total: usize,
    /// The commit that stopped, when Git recorded it.
    pub commit: Option<CommitInfo>,
}

/// Whether a rebase is in progress, with either of Git's rebase backends.
pub fn is_rebasing(repo: &Repository) -> bool {
    matches!(
        repo.state(),
        RepositoryState::Rebase | RepositoryState::RebaseInteractive | RepositoryState::RebaseMerge
    )
}

/// The progress of the rebase in progress, or `None` when there isn't one.
pub fn progress(repo: &Repository) -> Option<RebaseProgress> {
    if !is_rebasing(repo) {
        return None;
    }
    // The merge backend (Git's default) keeps its state in rebase-merge, the old apply
    // backend in rebase-apply, with different file names for the step counters.
    let (dir, step_file, total_file) = if repo.path().join("rebase-merge").is_dir() {
        (repo.path().join("rebase-merge"), "msgnum", "end")
    } else {
        (repo.path().join("rebase-apply"), "next", "last")
    };
    let read = |name: &str| std::fs::read_to_string(dir.join(name)).ok().map(|s| s.trim().to_owned());
    let number = |name: &str| read(name).and_then(|s| s.parse::<usize>().ok()).unwrap_or(0);
    let branch = read("head-name")
        .and_then(|h| h.strip_prefix("refs/heads/").map(str::to_owned));
    let onto = read("onto").map(|id| describe_commit(repo, &id));
    let commit = repo
        .find_reference("REBASE_HEAD")
        .ok()
        .and_then(|r| r.peel_to_commit().ok())
        .or_else(|| {
            let id = read("stopped-sha")?;
            repo.revparse_single(&id).ok()?.peel_to_commit().ok()
        })
        .map(|c| commit_info(&c));
    Some(RebaseProgress { branch, onto, step: number(step_file), total: number(total_file), commit })
}

/// A branch at `id` (remote branches first, as a rebase pull replays onto the upstream),
/// else its short id.
fn describe_commit(repo: &Repository, id: &str) -> String {
    let Ok(oid) = crate::parse_oid(repo, id) else { return id.to_owned() };
    for kind in [BranchType::Remote, BranchType::Local] {
        let Ok(branches) = repo.branches(Some(kind)) else { continue };
        for (branch, _) in branches.flatten() {
            if branch.get().target() == Some(oid) && !branch.get().name().unwrap_or("").ends_with("/HEAD") {
                return lossy(branch.get().shorthand_bytes());
            }
        }
    }
    id.chars().take(7).collect()
}

/// Explains why a rebase stopped. `what` starts the sentence, e.g. "Pulling with rebase".
/// The rebase is left in progress: the user resolves it, skips the commit or aborts.
pub(crate) fn stopped(repo: &Repository, what: &str, error: Error) -> Error {
    if !is_rebasing(repo) || !matches!(error, Error::Git(_)) {
        return error;
    }
    let Some(progress) = progress(repo) else { return error };
    let at = progress
        .commit
        .as_ref()
        .map(|c| format!(" at \"{}\"", c.summary))
        .unwrap_or_default();
    let step = if progress.total > 1 {
        format!(" (commit {} of {})", progress.step, progress.total)
    } else {
        String::new()
    };
    let conflicts = repo.index().map(|i| i.has_conflicts()).unwrap_or(false);
    if conflicts {
        return git2::Error::from_str(&format!(
            "{what} stopped on conflicts{at}{step}. Resolve them under Working changes, then press \
             Continue rebase. Skip drops that commit; Abort puts everything back as it was."
        ))
        .into();
    }
    git2::Error::from_str(&format!(
        "{what} stopped{at}{step}. Continue, skip that commit, or abort the rebase.\n\n{error}"
    ))
    .into()
}

/// Commits the resolved commit with its original message and replays the rest.
pub fn continue_rebase(path: impl AsRef<Path>) -> Result<String> {
    let repo = discover(path.as_ref())?;
    if !is_rebasing(&repo) {
        return Err(git2::Error::from_str("there's no rebase in progress").into());
    }
    if repo.index()?.has_conflicts() {
        return Err(git2::Error::from_str("some files still have conflicts; resolve and stage them first").into());
    }
    let unstaged = crate::changes::working_status(path.as_ref())?.unstaged;
    if !unstaged.is_empty() {
        return Err(git2::Error::from_str(
            "stage your changes before continuing; the rebase commits what's staged",
        )
        .into());
    }
    // With nothing staged the resolution undid the whole commit; git would stop again
    // asking to skip it, so say so directly.
    if staged_nothing(&repo)? {
        return Err(git2::Error::from_str(
            "after resolving, this commit changes nothing (the branch you're rebasing onto \
             already has it). Press Skip to drop it and carry on.",
        )
        .into());
    }
    match git(&repo, &["rebase", "--continue"]) {
        Ok(_) => Ok("Finished the rebase.".to_owned()),
        Err(e) => Err(stopped(&repo, "The rebase", e)),
    }
}

/// Drops the commit that stopped (and any changes made resolving it) and replays the rest.
pub fn skip_rebase_commit(path: impl AsRef<Path>) -> Result<String> {
    let repo = discover(path.as_ref())?;
    if !is_rebasing(&repo) {
        return Err(git2::Error::from_str("there's no rebase in progress").into());
    }
    match git(&repo, &["rebase", "--skip"]) {
        Ok(_) => Ok("Skipped that commit and finished the rebase.".to_owned()),
        Err(e) => Err(stopped(&repo, "The rebase", e)),
    }
}

/// Puts the branch, files and any stashed changes back to how they were before the rebase.
pub fn abort_rebase(path: impl AsRef<Path>) -> Result<()> {
    let repo = discover(path.as_ref())?;
    if !is_rebasing(&repo) {
        return Err(git2::Error::from_str("there's no rebase in progress").into());
    }
    git(&repo, &["rebase", "--abort"])?;
    Ok(())
}

/// Whether the index is the same as HEAD's tree.
fn staged_nothing(repo: &Repository) -> Result<bool> {
    let head = repo.head()?.peel_to_tree()?;
    let diff = repo.diff_tree_to_index(Some(&head), None, None)?;
    Ok(diff.deltas().len() == 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::branches::{self, Side};
    use crate::changes;
    use crate::sync::{PullMode, pull, pull_from};
    use std::fs;
    use std::process::Command;
    use tempfile::TempDir;

    fn run(dir: &Path, args: &[&str]) {
        let out = Command::new("git").args(args).current_dir(dir).output().unwrap();
        assert!(out.status.success(), "git {args:?}: {}", lossy(&out.stderr));
    }

    fn configure(dir: &Path) {
        run(dir, &["config", "user.name", "Ada"]);
        run(dir, &["config", "user.email", "ada@example.com"]);
        run(dir, &["config", "core.autocrlf", "false"]);
    }

    fn commit_file(dir: &Path, file: &str, content: &str, message: &str) -> String {
        fs::write(dir.join(file), content).unwrap();
        changes::stage_files(dir, &[file.to_owned()]).unwrap();
        changes::commit(dir, message, false).unwrap()
    }

    /// A remote where someone changed a.txt, and a clone ("mine") with two local commits:
    /// one that conflicts on a.txt and one that doesn't.
    fn diverged() -> (TempDir, std::path::PathBuf) {
        let root = TempDir::new().unwrap();
        let remote = root.path().join("remote.git");
        run(root.path(), &["init", "-q", "--bare", "-b", "main", remote.to_str().unwrap()]);
        let seed = root.path().join("seed");
        run(root.path(), &["clone", "-q", remote.to_str().unwrap(), seed.to_str().unwrap()]);
        configure(&seed);
        commit_file(&seed, "a.txt", "base\n", "base");
        run(&seed, &["push", "-q", "origin", "HEAD:main"]);
        let mine = root.path().join("mine");
        run(root.path(), &["clone", "-q", remote.to_str().unwrap(), mine.to_str().unwrap()]);
        configure(&mine);
        commit_file(&seed, "a.txt", "theirs\n", "their change");
        run(&seed, &["push", "-q"]);
        commit_file(&mine, "a.txt", "mine\n", "my change");
        commit_file(&mine, "b.txt", "b\n", "add b");
        (root, mine)
    }

    /// Commit summaries from HEAD back along first parents, newest first.
    fn log(dir: &Path) -> Vec<String> {
        let repo = Repository::open(dir).unwrap();
        let mut commit = repo.head().unwrap().peel_to_commit().unwrap();
        let mut summaries = vec![lossy(commit.summary_bytes().unwrap())];
        while let Ok(parent) = commit.parent(0) {
            summaries.push(lossy(parent.summary_bytes().unwrap()));
            commit = parent;
        }
        summaries
    }

    fn head_id(dir: &Path) -> git2::Oid {
        Repository::open(dir).unwrap().head().unwrap().target().unwrap()
    }

    #[test]
    fn a_conflicting_rebase_pull_stays_in_progress_and_can_be_continued() {
        let (_root, mine) = diverged();
        let err = pull(&mine, PullMode::Rebase).unwrap_err().to_string();
        assert!(err.contains("stopped on conflicts at \"my change\" (commit 1 of 2)"), "{err}");

        let status = changes::working_status(&mine).unwrap();
        let progress = status.rebase.expect("rebase in progress");
        assert_eq!(progress.branch.as_deref(), Some("main"));
        assert_eq!(progress.onto.as_deref(), Some("origin/main"));
        assert_eq!((progress.step, progress.total), (1, 2));
        assert_eq!(progress.commit.unwrap().summary, "my change");

        // Committing in the app or continuing with conflicts left is refused.
        assert!(changes::commit(&mine, "x", false).is_err());
        assert!(continue_rebase(&mine).is_err());

        // "Theirs" during a rebase is the commit being replayed: mine.
        branches::resolve_conflict(&mine, "a.txt", Side::Theirs).unwrap();
        assert_eq!(continue_rebase(&mine).unwrap(), "Finished the rebase.");

        let repo = Repository::open(&mine).unwrap();
        assert_eq!(repo.state(), RepositoryState::Clean);
        assert!(repo.head().unwrap().is_branch());
        assert_eq!(fs::read_to_string(mine.join("a.txt")).unwrap(), "mine\n");
        assert!(mine.join("b.txt").exists());
        assert_eq!(log(&mine), ["add b", "my change", "their change", "base"]);
    }

    #[test]
    fn a_commit_can_be_skipped() {
        let (_root, mine) = diverged();
        assert!(pull(&mine, PullMode::Rebase).is_err());
        assert_eq!(skip_rebase_commit(&mine).unwrap(), "Skipped that commit and finished the rebase.");
        assert_eq!(fs::read_to_string(mine.join("a.txt")).unwrap(), "theirs\n");
        assert_eq!(log(&mine), ["add b", "their change", "base"]);
    }

    #[test]
    fn taking_the_upstream_side_asks_to_skip() {
        let (_root, mine) = diverged();
        assert!(pull(&mine, PullMode::Rebase).is_err());
        branches::resolve_conflict(&mine, "a.txt", Side::Ours).unwrap();
        let err = continue_rebase(&mine).unwrap_err().to_string();
        assert!(err.contains("Press Skip"), "{err}");
        skip_rebase_commit(&mine).unwrap();
        assert_eq!(log(&mine), ["add b", "their change", "base"]);
    }

    #[test]
    fn abort_puts_everything_back_including_uncommitted_changes() {
        let (_root, mine) = diverged();
        let before = head_id(&mine);
        fs::write(mine.join("b.txt"), "edited\n").unwrap();

        let err = pull_from(&mine, "origin/main", PullMode::Rebase).unwrap_err().to_string();
        assert!(err.contains("stopped on conflicts"), "{err}");
        assert!(pull(&mine, PullMode::Rebase).unwrap_err().to_string().contains("rebase is in progress"));

        abort_rebase(&mine).unwrap();
        let repo = Repository::open(&mine).unwrap();
        assert_eq!(repo.state(), RepositoryState::Clean);
        assert_eq!(head_id(&mine), before);
        assert_eq!(fs::read_to_string(mine.join("a.txt")).unwrap(), "mine\n");
        // The autostash came back.
        assert_eq!(fs::read_to_string(mine.join("b.txt")).unwrap(), "edited\n");
        assert!(abort_rebase(&mine).is_err());
    }

    #[test]
    fn a_later_commit_that_conflicts_stops_again() {
        let (_root, mine) = diverged();
        // A third local commit that also conflicts with the remote.
        commit_file(&mine, "a.txt", "mine again\n", "my second change");
        assert!(pull(&mine, PullMode::Rebase).is_err());
        fs::write(mine.join("a.txt"), "merged\n").unwrap();
        changes::stage_files(&mine, &["a.txt".to_owned()]).unwrap();
        let err = continue_rebase(&mine).unwrap_err().to_string();
        assert!(err.contains("at \"my second change\" (commit 3 of 3)"), "{err}");
        branches::resolve_conflict(&mine, "a.txt", Side::Theirs).unwrap();
        continue_rebase(&mine).unwrap();
        assert_eq!(fs::read_to_string(mine.join("a.txt")).unwrap(), "mine again\n");
        assert_eq!(log(&mine), ["my second change", "add b", "my change", "their change", "base"]);
    }
}
