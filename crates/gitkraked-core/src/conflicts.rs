//! The three-way conflict editor's backend: splits a conflicted file into the parts both
//! sides agree on and the conflicting parts (ours, the common ancestor, theirs), and saves
//! the user's resolution.

use std::path::Path;

use git2::{IndexConflict, MergeFileInput, MergeFileOptions, Repository};
use serde::Serialize;

use crate::{Result, discover};

/// A run of lines in a conflicted file.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ConflictChunk {
    /// Lines both sides agree on (or that merged cleanly).
    Same { text: String },
    /// Lines the two sides changed differently. `base` is the common ancestor's version.
    Conflict { ours: String, base: String, theirs: String },
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ConflictFile {
    pub path: String,
    /// False when that side deleted the file; there is then nothing to edit line by line.
    pub ours_exists: bool,
    pub theirs_exists: bool,
    /// False when both sides added the file, so there's no common ancestor.
    pub has_base: bool,
    /// Binary or not UTF-8: only one side or the other can be taken.
    pub binary: bool,
    /// The file in order; empty when `binary` or one side deleted it.
    pub chunks: Vec<ConflictChunk>,
}

/// Long markers so that lines in the file itself can't be mistaken for them.
const MARKER_SIZE: usize = 24;

/// The three versions of a conflicted `file`, merged and split into chunks. Starts from what
/// Git recorded in the index, so edits already made to the file on disk aren't included.
pub fn conflict_file(path: impl AsRef<Path>, file: &str) -> Result<ConflictFile> {
    let repo = discover(path.as_ref())?;
    let conflict = find_conflict(&repo, file)?;
    let blob = |entry: &Option<git2::IndexEntry>| -> Result<Option<Vec<u8>>> {
        match entry {
            Some(e) => Ok(Some(repo.find_blob(e.id)?.content().to_vec())),
            None => Ok(None),
        }
    };
    let (base, ours, theirs) = (blob(&conflict.ancestor)?, blob(&conflict.our)?, blob(&conflict.their)?);
    let mut result = ConflictFile {
        path: file.to_owned(),
        ours_exists: ours.is_some(),
        theirs_exists: theirs.is_some(),
        has_base: base.is_some(),
        binary: false,
        chunks: Vec::new(),
    };
    let (Some(ours), Some(theirs)) = (ours, theirs) else { return Ok(result) };
    let base = base.unwrap_or_default();
    let is_text = |b: &[u8]| !b.contains(&0) && std::str::from_utf8(b).is_ok();
    if ![&base, &ours, &theirs].into_iter().all(|b| is_text(b)) {
        result.binary = true;
        return Ok(result);
    }

    let mut options = MergeFileOptions::new();
    options
        .style_diff3(true)
        .marker_size(MARKER_SIZE as u16)
        .ancestor_label("base")
        .our_label("ours")
        .their_label("theirs");
    let merged = git2::merge_file(&input(&base, file), &input(&ours, file), &input(&theirs, file), Some(&mut options))?;
    let text = std::str::from_utf8(merged.content())
        .map_err(|_| git2::Error::from_str(&format!("{file} didn't merge as text")))?;
    result.chunks = parse_markers(text);
    Ok(result)
}

fn input<'a>(content: &'a [u8], file: &str) -> MergeFileInput<'a> {
    let mut input = MergeFileInput::new();
    input.content(content).path(file);
    input
}

/// Splits diff3-style merge output into chunks.
fn parse_markers(text: &str) -> Vec<ConflictChunk> {
    let marker = |c: char| c.to_string().repeat(MARKER_SIZE);
    let (start, mid, sep, end) = (marker('<'), marker('|'), marker('='), marker('>'));
    let is = |line: &str, m: &str| {
        line.strip_prefix(m)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with([' ', '\r', '\n']))
    };

    enum Part {
        Same,
        Ours,
        Base,
        Theirs,
    }
    let mut chunks = Vec::new();
    let mut part = Part::Same;
    let (mut same, mut ours, mut base, mut theirs) = (String::new(), String::new(), String::new(), String::new());
    for line in text.split_inclusive('\n') {
        match part {
            Part::Same if is(line, &start) => {
                if !same.is_empty() {
                    chunks.push(ConflictChunk::Same { text: std::mem::take(&mut same) });
                }
                part = Part::Ours;
            }
            Part::Ours if is(line, &mid) => part = Part::Base,
            Part::Ours | Part::Base if is(line, &sep) => part = Part::Theirs,
            Part::Theirs if is(line, &end) => {
                chunks.push(ConflictChunk::Conflict {
                    ours: std::mem::take(&mut ours),
                    base: std::mem::take(&mut base),
                    theirs: std::mem::take(&mut theirs),
                });
                part = Part::Same;
            }
            Part::Same => same.push_str(line),
            Part::Ours => ours.push_str(line),
            Part::Base => base.push_str(line),
            Part::Theirs => theirs.push_str(line),
        }
    }
    if !same.is_empty() {
        chunks.push(ConflictChunk::Same { text: same });
    }
    chunks
}

/// Writes `content` as the resolved `file` and stages it, which marks the conflict resolved.
pub fn save_resolution(path: impl AsRef<Path>, file: &str, content: &str) -> Result<()> {
    let repo = discover(path.as_ref())?;
    find_conflict(&repo, file)?;
    let workdir = repo
        .workdir()
        .ok_or_else(|| git2::Error::from_str("bare repository"))?;
    std::fs::write(workdir.join(file), content)
        .map_err(|e| git2::Error::from_str(&format!("couldn't write {file}: {e}")))?;
    let mut index = repo.index()?;
    index.add_path(Path::new(file))?;
    index.write()?;
    Ok(())
}

fn find_conflict(repo: &Repository, file: &str) -> Result<IndexConflict> {
    Ok(repo
        .index()?
        .conflicts()?
        .filter_map(|c| c.ok())
        .find(|c| {
            [&c.our, &c.their, &c.ancestor]
                .into_iter()
                .flatten()
                .any(|e| e.path == file.as_bytes())
        })
        .ok_or_else(|| git2::Error::from_str(&format!("{file} isn't conflicted")))?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{branches, changes};
    use std::fs;
    use tempfile::TempDir;

    fn setup(base: &str) -> TempDir {
        let dir = TempDir::new().unwrap();
        let repo = Repository::init_opts(dir.path(), git2::RepositoryInitOptions::new().initial_head("main")).unwrap();
        let mut config = repo.config().unwrap();
        config.set_str("user.name", "Ada").unwrap();
        config.set_str("user.email", "ada@example.com").unwrap();
        config.set_bool("core.autocrlf", false).unwrap();
        write(dir.path(), "a.txt", base);
        dir
    }

    fn write(dir: &Path, file: &str, content: &str) {
        fs::write(dir.join(file), content).unwrap();
        changes::stage_files(dir, &[file.to_owned()]).unwrap();
        changes::commit(dir, &format!("write {file}"), false).unwrap();
    }

    /// Merges a `feature` branch that wrote `theirs` into main, which wrote `ours`.
    fn conflicted(base: &str, ours: &str, theirs: &str) -> TempDir {
        let dir = setup(base);
        branches::create_branch(dir.path(), "feature", None, true).unwrap();
        write(dir.path(), "a.txt", theirs);
        branches::checkout_branch(dir.path(), "main").unwrap();
        write(dir.path(), "a.txt", ours);
        assert_eq!(branches::merge_branch(dir.path(), "feature").unwrap(), branches::MergeResult::Conflicts);
        dir
    }

    fn same(text: &str) -> ConflictChunk {
        ConflictChunk::Same { text: text.into() }
    }

    fn conflict(ours: &str, base: &str, theirs: &str) -> ConflictChunk {
        ConflictChunk::Conflict { ours: ours.into(), base: base.into(), theirs: theirs.into() }
    }

    #[test]
    fn splits_a_file_into_agreed_and_conflicting_parts() {
        let dir = conflicted(
            "one\ntwo\nthree\nfour\nfive\nsix\n",
            "one\nTWO\nthree\nfour\nfive\nsix (ours)\n",
            "one\n2\nthree\nfour\nfive\nsix (theirs)\nseven\n",
        );
        let file = conflict_file(dir.path(), "a.txt").unwrap();
        assert!(file.ours_exists && file.theirs_exists && file.has_base && !file.binary);
        assert_eq!(
            file.chunks,
            [
                same("one\n"),
                conflict("TWO\n", "two\n", "2\n"),
                same("three\nfour\nfive\n"),
                conflict("six (ours)\n", "six\n", "six (theirs)\nseven\n"),
            ]
        );

        save_resolution(dir.path(), "a.txt", "one\n2\nthree\nfour\nfive\nsix (both)\n").unwrap();
        let status = changes::working_status(dir.path()).unwrap();
        assert!(status.unstaged.is_empty(), "{:?}", status.unstaged);
        assert_eq!(fs::read_to_string(dir.path().join("a.txt")).unwrap(), "one\n2\nthree\nfour\nfive\nsix (both)\n");
        assert!(save_resolution(dir.path(), "a.txt", "again").is_err(), "no longer conflicted");
    }

    #[test]
    fn lines_that_look_like_markers_stay_text() {
        let dir = conflicted("<<<<<<< x\nbase\n", "<<<<<<< x\nours\n", "<<<<<<< x\ntheirs\n");
        let file = conflict_file(dir.path(), "a.txt").unwrap();
        assert_eq!(file.chunks, [same("<<<<<<< x\n"), conflict("ours\n", "base\n", "theirs\n")]);
    }

    #[test]
    fn a_deleted_side_or_binary_file_has_no_chunks() {
        let dir = setup("base\n");
        branches::create_branch(dir.path(), "feature", None, true).unwrap();
        fs::remove_file(dir.path().join("a.txt")).unwrap();
        changes::stage_files(dir.path(), &["a.txt".to_owned()]).unwrap();
        changes::commit(dir.path(), "delete a", false).unwrap();
        write(dir.path(), "b.bin", "\0theirs");
        branches::checkout_branch(dir.path(), "main").unwrap();
        write(dir.path(), "a.txt", "ours\n");
        write(dir.path(), "b.bin", "\0ours");
        assert_eq!(branches::merge_branch(dir.path(), "feature").unwrap(), branches::MergeResult::Conflicts);

        let deleted = conflict_file(dir.path(), "a.txt").unwrap();
        assert!(deleted.ours_exists && !deleted.theirs_exists && deleted.chunks.is_empty());
        let binary = conflict_file(dir.path(), "b.bin").unwrap();
        assert!(binary.binary && !binary.has_base && binary.chunks.is_empty());
    }

    #[test]
    fn a_file_without_a_conflict_is_refused() {
        let dir = setup("base\n");
        assert!(conflict_file(dir.path(), "a.txt").is_err());
    }
}
