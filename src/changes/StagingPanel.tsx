import { chooseDialog, confirmDialog } from "../ui/dialogs";
import { useEffect, useState } from "react";
import { editIdentity, offerFix } from "../repos/fixes";
import {
  Identity,
  WorkingStatus,
  abortMerge,
  abortCherryPick,
  abortRebase,
  asCommandError,
  continueCherryPick,
  continueRebase,
  skipRebaseCommit,
  commit,
  commitDetails,
  getIdentity,
  resolveConflict,
  stageFiles,
  unstageFiles,
} from "../api";
import { Section } from "../ui/Section";
import { FileList } from "./FileList";
import { FileViewToggle } from "./FileViewToggle";
import { sideNames } from "../conflicts/merge";

/** Thrown by an action the user called off; `run` stops without showing an error. */
const CANCELLED = Symbol("cancelled");

/** Shows what a refusing hook printed; resolves true to commit again without hooks. */
async function askToSkipHooks(hook: string, output: string): Promise<boolean> {
  const choice = await chooseDialog<"close" | "skip">({
    title: `The ${hook} hook stopped the commit`,
    message: output.trim() || `The ${hook} hook failed without printing anything.`,
    tone: "error",
    copyable: true,
    dismissValue: "close",
    actions: [
      { label: "Close", value: "close", primary: true },
      { label: "Commit without hooks", value: "skip" },
    ],
  });
  return choice === "skip";
}

interface Props {
  repoPath: string;
  status: WorkingStatus;
  /** The HEAD commit id, for prefilling the message when amending. */
  headCommit: string | null;
  activeFile?: { path: string; staged: boolean };
  onOpenFile: (file: string, staged: boolean) => void;
  /** Opens the three-way editor for a conflicted file. */
  onOpenConflict: (file: string) => void;
  /** Called after anything changes the index or HEAD, so the app can refresh. */
  onChanged: (committed: boolean) => void;
}

/** The right-hand panel for uncommitted work: unstaged and staged files and the commit box. */
export function StagingPanel({ repoPath, status, headCommit, activeFile, onOpenFile, onOpenConflict, onChanged }: Props) {
  const [summary, setSummary] = useState("");
  const [description, setDescription] = useState("");
  const [amend, setAmend] = useState(false);
  const [busy, setBusy] = useState(false);

  const [identity, setIdentity] = useState<Identity | null>(null);

  useEffect(() => {
    let live = true;
    getIdentity(repoPath).then((who) => live && setIdentity(who), () => live && setIdentity(null));
    return () => {
      live = false;
    };
  }, [repoPath]);

  const reloadIdentity = () => getIdentity(repoPath).then(setIdentity, () => setIdentity(null));

  /** Runs an action; a fixable failure (e.g. no name and email yet) is offered its fix and retried. */
  async function run(action: () => Promise<unknown>, committed = false) {
    setBusy(true);
    try {
      for (let attempt = 0; ; attempt++) {
        try {
          await action();
          onChanged(committed);
          return true;
        } catch (e) {
          if (e === CANCELLED || !(await offerFix(e, repoPath)) || attempt >= 2) return false;
          reloadIdentity();
        }
      }
    } finally {
      setBusy(false);
    }
  }

  async function changeIdentity() {
    if (await editIdentity(repoPath)) reloadIdentity();
  }

  async function toggleAmend(on: boolean) {
    setAmend(on);
    // Start from the last commit's message, as `git commit --amend` does.
    if (on && !summary.trim() && headCommit) {
      try {
        const [first, ...rest] = (await commitDetails(repoPath, headCommit)).message.split("\n");
        setSummary(first);
        setDescription(rest.join("\n").trim());
      } catch {
        // Leave the box empty; the user can still type a message.
      }
    }
  }

  async function confirmAbort() {
    const sure = await confirmDialog({
      title: "Abort the merge?",
      message: "Files go back to how they were before the merge, and any conflict fixes are lost.",
      confirmLabel: "Abort merge",
      cancelLabel: "Keep merging",
      danger: true,
    });
    if (sure) run(() => abortMerge(repoPath), true);
  }

  async function doCommit() {
    const message = description.trim() ? `${summary.trim()}\n\n${description.trim()}` : summary.trim();
    // Hooks run on every attempt until the user chooses to skip them after one refuses.
    let skipHooks = false;
    const attempt = async () => {
      try {
        await commit(repoPath, message, amend, skipHooks);
      } catch (e) {
        const error = asCommandError(e);
        if (error.kind !== "hookFailed") throw e;
        if (!(await askToSkipHooks(error.hook, error.output))) throw CANCELLED;
        skipHooks = true;
        await commit(repoPath, message, amend, true);
      }
    };
    if (await run(attempt, true)) {
      setSummary("");
      setDescription("");
      setAmend(false);
    }
  }

  const paths = (files: { path: string }[]) => files.map((f) => f.path);
  const canCommit = !busy && summary.trim() !== "" && (status.staged.length > 0 || amend || status.merging);
  const active = (staged: boolean) => (activeFile?.staged === staged ? activeFile.path : undefined);

  async function confirmAbortPick() {
    const sure = await confirmDialog({
      title: "Abort the cherry-pick?",
      message: "The branch goes back to how it was before the cherry-pick started.",
      confirmLabel: "Abort cherry-pick",
      cancelLabel: "Keep going",
      danger: true,
    });
    if (sure) run(() => abortCherryPick(repoPath), true);
  }

  /** Rebase actions refresh even when they fail: a continue can stop again on the next commit. */
  async function rebaseAction(action: () => Promise<unknown>) {
    if (!(await run(action, true))) onChanged(true);
  }

  async function confirmSkip() {
    const sure = await confirmDialog({
      title: "Skip this commit?",
      message: `${rebase?.commit ? `"${rebase.commit.summary}"` : "The commit that stopped"} is left out of the rebased branch, along with any conflict fixes made for it. The rest of the commits carry on.`,
      confirmLabel: "Skip commit",
      cancelLabel: "Keep resolving",
      danger: true,
    });
    if (sure) rebaseAction(() => skipRebaseCommit(repoPath));
  }

  async function confirmAbortRebase() {
    const sure = await confirmDialog({
      title: "Abort the rebase?",
      message: "The branch and your files go back to how they were before the rebase started, and any conflict fixes are lost.",
      confirmLabel: "Abort rebase",
      cancelLabel: "Keep going",
      danger: true,
    });
    if (sure) rebaseAction(() => abortRebase(repoPath));
  }

  const conflicted = status.unstaged.some((f) => f.kind === "conflicted");
  const rebase = status.rebase;
  // In a rebase Git's "ours" is the branch being rebased onto and "theirs" is your commit.
  const names = sideNames(status);
  const sides = {
    ours: { label: names.ours.label, title: `Take ${names.ours.detail}` },
    theirs: { label: names.theirs.label, title: `Take ${names.theirs.detail}` },
  };

  return (
    <div className="panel staging">
      {status.cherryPicking && (
        <div className="banner">
          <p>
            A cherry-pick stopped on conflicts. For each conflicted file, take one side or fix it by hand and stage
            it, then continue. The commit keeps its original message.
          </p>
          <span className="banner-actions">
            <button
              className="small primary"
              disabled={busy || conflicted}
              title={conflicted ? "Resolve the conflicted files first" : "Commit the picked change and carry on"}
              onClick={() => run(() => continueCherryPick(repoPath), true)}
            >
              Continue cherry-pick
            </button>
            <button className="small" disabled={busy} onClick={confirmAbortPick}>
              Abort
            </button>
          </span>
        </div>
      )}
      {rebase && (
        <div className="banner">
          <p>
            Rebasing {rebase.branch ?? "HEAD"}
            {rebase.onto && ` onto ${rebase.onto}`}
            {rebase.total > 0 && `, commit ${rebase.step} of ${rebase.total}`}
            {rebase.commit && (
              <>
                : <strong>{rebase.commit.summary}</strong>
              </>
            )}
            . For each conflicted file, take one side or fix it by hand and stage it, then continue. The commit keeps
            its original message.
          </p>
          <span className="banner-actions">
            <button
              className="small primary"
              disabled={busy || conflicted}
              title={conflicted ? "Resolve the conflicted files first" : "Commit this one and replay the rest"}
              onClick={() => rebaseAction(() => continueRebase(repoPath))}
            >
              Continue rebase
            </button>
            <button className="small" disabled={busy} title="Leave this commit out and carry on" onClick={confirmSkip}>
              Skip
            </button>
            <button className="small" disabled={busy} onClick={confirmAbortRebase}>
              Abort
            </button>
          </span>
        </div>
      )}
      {status.merging && (
        <div className="banner">
          <p>
            A merge is in progress. For each conflicted file, take one side or fix it by hand and stage it,
            then commit.
          </p>
          <button className="small" disabled={busy} onClick={confirmAbort}>
            Abort merge
          </button>
        </div>
      )}

      <div className="panel-toolbar">
        <FileViewToggle />
      </div>

      <Section
        id="unstaged"
        title={`Unstaged (${status.unstaged.length})`}
        actions={
          status.unstaged.length > 0 && (
            <button className="small" disabled={busy} onClick={() => run(() => stageFiles(repoPath, paths(status.unstaged)))}>
              Stage all
            </button>
          )
        }
      >
        <FileList
          files={status.unstaged}
          activePath={active(false)}
          onOpen={(f) => (f.kind === "conflicted" ? onOpenConflict(f.path) : onOpenFile(f.path, false))}
          actions={(f) =>
            f.kind === "conflicted"
              ? [
                  { label: "Edit", title: "Resolve it line by line in the conflict editor", run: () => onOpenConflict(f.path) },
                  { ...sides.ours, run: () => run(() => resolveConflict(repoPath, f.path, "ours")) },
                  { ...sides.theirs, run: () => run(() => resolveConflict(repoPath, f.path, "theirs")) },
                  { label: "Resolved", title: "Stage the file as you've edited it", run: () => run(() => stageFiles(repoPath, [f.path])) },
                ]
              : [{ label: "Stage", run: () => run(() => stageFiles(repoPath, [f.path])) }]
          }
          folderActions={(files) => {
            // Conflicted files are left out: staging one marks it resolved.
            const ready = files.filter((f) => f.kind !== "conflicted");
            return ready.length
              ? [{ label: "Stage", title: "Stage every file in this folder", run: () => run(() => stageFiles(repoPath, paths(ready))) }]
              : [];
          }}
        />
      </Section>

      <Section
        id="staged"
        title={`Staged (${status.staged.length})`}
        actions={
          status.staged.length > 0 && (
            <button className="small" disabled={busy} onClick={() => run(() => unstageFiles(repoPath, paths(status.staged)))}>
              Unstage all
            </button>
          )
        }
      >
        <FileList
          files={status.staged}
          activePath={active(true)}
          onOpen={(f) => onOpenFile(f.path, true)}
          actions={(f) => [{ label: "Unstage", run: () => run(() => unstageFiles(repoPath, [f.path])) }]}
          folderActions={(files) => [
            { label: "Unstage", title: "Unstage every file in this folder", run: () => run(() => unstageFiles(repoPath, paths(files))) },
          ]}
        />
      </Section>

      {!status.cherryPicking && !rebase && <section className="commit-box">
        <input
          placeholder="Summary"
          value={summary}
          onChange={(e) => setSummary(e.target.value)}
          onKeyDown={(e) => e.key === "Enter" && (e.ctrlKey || e.metaKey) && canCommit && doCommit()}
        />
        <textarea
          placeholder="Description (optional)"
          rows={4}
          value={description}
          onChange={(e) => setDescription(e.target.value)}
          onKeyDown={(e) => e.key === "Enter" && (e.ctrlKey || e.metaKey) && canCommit && doCommit()}
        />
        <label className="checkbox">
          <input type="checkbox" checked={amend} disabled={!headCommit} onChange={(e) => toggleAmend(e.target.checked)} />
          Amend the last commit
        </label>
        <button className="primary" disabled={!canCommit} onClick={doCommit}>
          {amend ? "Amend commit" : status.staged.length > 0 ? `Commit ${status.staged.length} ${status.staged.length === 1 ? "file" : "files"}` : "Commit"}
        </button>
        <p className="commit-identity">
          {identity?.name && identity.email ? (
            <>
              <span title={`${identity.name} <${identity.email}>${identity.local ? " (this repository only)" : ""}`}>
                As {identity.name}
                {identity.local ? " (this repository)" : ""}
              </span>{" "}
              · <button onClick={changeIdentity}>Change</button>
            </>
          ) : (
            <button onClick={changeIdentity}>Set your name and email</button>
          )}
        </p>
      </section>}
    </div>
  );
}
