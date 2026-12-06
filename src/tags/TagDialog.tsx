import { FormEvent, useState } from "react";
import { asCommandError, createTag } from "../api";

interface Props {
  repoPath: string;
  /** The commit to tag; null tags HEAD. */
  target: string | null;
  /** How the commit is described in the dialog, e.g. "the current commit" or "a1b2c3d". */
  targetLabel: string;
  /** Remotes the new tag can be pushed to. */
  remotes: string[];
  /** Called once the tag exists; `pushTo` is the remote to push it to, if one was chosen. */
  onCreated: (name: string, pushTo: string | null) => void;
  onClose: () => void;
}

/** Creates a tag, annotated when it has a message, and optionally pushes it. */
export function TagDialog({ repoPath, target, targetLabel, remotes, onCreated, onClose }: Props) {
  const [name, setName] = useState("");
  const [message, setMessage] = useState("");
  const [push, setPush] = useState(false);
  const [remote, setRemote] = useState(remotes.includes("origin") ? "origin" : (remotes[0] ?? ""));
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  async function submit(e: FormEvent) {
    e.preventDefault();
    setBusy(true);
    setError(null);
    try {
      await createTag(repoPath, name.trim(), target, message.trim() || null);
      onCreated(name.trim(), push && remote ? remote : null);
    } catch (err) {
      setError(asCommandError(err).message);
      setBusy(false);
    }
  }

  return (
    <div className="overlay" onKeyDown={(e) => e.key === "Escape" && !busy && onClose()}>
      <form className="dialog" onSubmit={submit}>
        <h2>New tag on {targetLabel}</h2>
        <p className="muted dialog-hint">
          A tag marks a commit, usually a release, with a name that doesn't move.
        </p>
        <label>
          Name
          <input
            autoFocus
            placeholder="v1.0.0"
            value={name}
            onChange={(e) => setName(e.target.value)}
            disabled={busy}
            spellCheck={false}
          />
        </label>
        <label>
          Message (optional)
          <textarea
            rows={3}
            placeholder="What's in this release"
            value={message}
            onChange={(e) => setMessage(e.target.value)}
            disabled={busy}
          />
        </label>
        <p className="muted dialog-hint">
          With a message it's an annotated tag, which records who tagged it and when. Release tools
          usually expect one.
        </p>
        {remotes.length > 0 && (
          <label className="checkbox">
            <input type="checkbox" checked={push} onChange={(e) => setPush(e.target.checked)} disabled={busy} />
            Push it to{" "}
            {remotes.length === 1 ? (
              remote
            ) : (
              <select style={{ width: "auto" }} value={remote} onChange={(e) => setRemote(e.target.value)} disabled={busy}>
                {remotes.map((r) => (
                  <option key={r}>{r}</option>
                ))}
              </select>
            )}
          </label>
        )}
        {error && <p className="error-text">{error}</p>}
        <div className="dialog-actions">
          <button type="button" onClick={onClose} disabled={busy}>
            Cancel
          </button>
          <button type="submit" className="primary" disabled={busy || !name.trim()}>
            {busy ? "Creating…" : push && remote ? "Create and push" : "Create tag"}
          </button>
        </div>
      </form>
    </div>
  );
}
