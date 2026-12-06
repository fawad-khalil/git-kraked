import { useEffect, useState } from "react";
import { ConflictChunk, ConflictFile, asCommandError, conflictFile, resolveConflict, saveResolution } from "../api";
import { Resolution, SideName, assemble, joinTexts, pickedText, splitLines, toggleLine, unresolved } from "./merge";
import "./ConflictEditor.css";

interface Props {
  repoPath: string;
  file: string;
  sides: { ours: SideName; theirs: SideName };
  onClose: () => void;
  /** Called once the file is resolved and staged. */
  onSaved: () => void;
}

/** Agreed runs longer than this are folded, showing a few lines either side. */
const FOLD_LINES = 8;
const FOLD_KEEP = 3;

/**
 * A three-way editor for one conflicted file: each conflict shows both sides and their
 * common ancestor; take a side, both, or single lines, or type the result.
 */
export function ConflictEditor({ repoPath, file, sides, onClose, onSaved }: Props) {
  const [data, setData] = useState<ConflictFile | null>(null);
  const [resolutions, setResolutions] = useState<Resolution[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    let live = true;
    setData(null);
    setError(null);
    conflictFile(repoPath, file).then(
      (d) => {
        if (!live) return;
        setData(d);
        setResolutions(d.chunks.filter((c) => c.kind === "conflict").map(unresolved));
      },
      (e) => live && setError(asCommandError(e).message),
    );
    return () => {
      live = false;
    };
  }, [repoPath, file]);

  const result = data ? assemble(data.chunks, resolutions) : null;
  const done = resolutions.filter((r) => r.text !== null).length;

  async function act(action: () => Promise<void>) {
    setSaving(true);
    setError(null);
    try {
      await action();
      onSaved();
    } catch (e) {
      setError(asCommandError(e).message);
    } finally {
      setSaving(false);
    }
  }

  const save = () => result !== null && act(() => saveResolution(repoPath, file, result));
  const takeWhole = (side: "ours" | "theirs") => act(() => resolveConflict(repoPath, file, side));

  function update(index: number, next: Resolution) {
    setResolutions((list) => list.map((r, i) => (i === index ? next : r)));
  }

  let conflictIndex = 0;
  const lineEditor = data && !data.binary && data.oursExists && data.theirsExists;

  return (
    <div className="diff conflict-editor">
      <header className="diff-header">
        <span className="file-path" title={file}>
          {file}
        </span>
        {lineEditor && resolutions.length > 0 && (
          <span className="muted">
            {done} of {resolutions.length} {resolutions.length === 1 ? "conflict" : "conflicts"} resolved
          </span>
        )}
        {lineEditor && (
          <button
            className="small primary"
            disabled={saving || result === null}
            title={result === null ? "Resolve every conflict first" : "Write the file and stage it as resolved"}
            onClick={save}
          >
            Save and mark resolved
          </button>
        )}
        <button className="small" onClick={onClose} title="Back to the graph">
          Close
        </button>
      </header>
      <div className="diff-body">
        {error && <p className="error-text pad">{error}</p>}
        {!data && !error && <p className="muted pad">Loading…</p>}
        {data && !lineEditor && (
          <div className="pad conflict-whole">
            <p>
              {data.binary
                ? "This file isn't text, so it can only be resolved by taking one side's version."
                : !data.oursExists
                  ? `${sides.ours.label} deleted this file and ${sides.theirs.label.toLowerCase()} changed it.`
                  : `${sides.theirs.label} deleted this file and ${sides.ours.label.toLowerCase()} changed it.`}
            </p>
            <span className="banner-actions">
              <button className="small" disabled={saving} title={`Take ${sides.ours.detail}`} onClick={() => takeWhole("ours")}>
                {data.oursExists ? `Take ${sides.ours.label}` : "Delete the file"}
              </button>
              <button
                className="small"
                disabled={saving}
                title={`Take ${sides.theirs.detail}`}
                onClick={() => takeWhole("theirs")}
              >
                {data.theirsExists ? `Take ${sides.theirs.label}` : "Delete the file"}
              </button>
            </span>
          </div>
        )}
        {lineEditor && data.chunks.length === 0 && <p className="muted pad">This file is empty on both sides.</p>}
        {lineEditor &&
          data.chunks.map((chunk, i) => {
            if (chunk.kind === "same") return <SameBlock key={i} text={chunk.text} />;
            const index = conflictIndex++;
            return (
              <ConflictBlock
                key={i}
                number={index + 1}
                chunk={chunk}
                hasBase={data.hasBase}
                sides={sides}
                resolution={resolutions[index] ?? unresolved()}
                onChange={(r) => update(index, r)}
              />
            );
          })}
      </div>
    </div>
  );
}

/** Lines both sides agree on; long runs are folded. */
function SameBlock({ text }: { text: string }) {
  const lines = splitLines(text);
  const [open, setOpen] = useState(false);
  if (open || lines.length <= FOLD_LINES) return <pre className="conflict-same">{text}</pre>;
  return (
    <pre className="conflict-same">
      {lines.slice(0, FOLD_KEEP).join("")}
      <button className="conflict-fold" onClick={() => setOpen(true)}>
        {lines.length - 2 * FOLD_KEEP} unchanged lines
      </button>
      {lines.slice(-FOLD_KEEP).join("")}
    </pre>
  );
}

interface BlockProps {
  number: number;
  chunk: Extract<ConflictChunk, { kind: "conflict" }>;
  hasBase: boolean;
  sides: { ours: SideName; theirs: SideName };
  resolution: Resolution;
  onChange: (r: Resolution) => void;
}

function ConflictBlock({ number, chunk, hasBase, sides, resolution, onChange }: BlockProps) {
  const take = (text: string) => onChange({ text, ours: [], theirs: [] });
  const pick = (side: "ours" | "theirs", line: number) => {
    const picked = { ours: resolution.ours, theirs: resolution.theirs, [side]: toggleLine(resolution[side], line) };
    const any = picked.ours.length + picked.theirs.length > 0;
    onChange({ ...picked, text: any ? pickedText(chunk.ours, chunk.theirs, picked) : null });
  };
  const resolved = resolution.text !== null;
  const rows = Math.max(2, splitLines(resolution.text ?? "").length + 1);

  return (
    <section className={`conflict-block${resolved ? " resolved" : ""}`}>
      <header className="conflict-actions">
        <strong>Conflict {number}</strong>
        <span className={resolved ? "conflict-state done" : "conflict-state"}>{resolved ? "Resolved" : "Not resolved"}</span>
        <span className="spacer" />
        <button className="small" title={`Take ${sides.ours.detail}`} onClick={() => take(chunk.ours)}>
          {sides.ours.label}
        </button>
        <button className="small" title={`Take ${sides.theirs.detail}`} onClick={() => take(chunk.theirs)}>
          {sides.theirs.label}
        </button>
        <button
          className="small"
          title={`${sides.ours.label}'s lines, then ${sides.theirs.label.toLowerCase()}'s`}
          onClick={() => take(joinTexts(chunk.ours, chunk.theirs))}
        >
          Both, {sides.ours.label.toLowerCase()} first
        </button>
        <button
          className="small"
          title={`${sides.theirs.label}'s lines, then ${sides.ours.label.toLowerCase()}'s`}
          onClick={() => take(joinTexts(chunk.theirs, chunk.ours))}
        >
          Both, {sides.theirs.label.toLowerCase()} first
        </button>
        {hasBase && (
          <button className="small" title="Keep the common ancestor's version, dropping both changes" onClick={() => take(chunk.base)}>
            Base
          </button>
        )}
        {resolved && (
          <button className="small" title="Undo this conflict's resolution" onClick={() => onChange(unresolved())}>
            Reset
          </button>
        )}
      </header>
      <div className={`conflict-sides${hasBase ? " with-base" : ""}`}>
        <SideColumn name={sides.ours} text={chunk.ours} picked={resolution.ours} onPick={(l) => pick("ours", l)} />
        {hasBase && <SideColumn name={{ label: "Base", detail: "the common ancestor's version" }} text={chunk.base} />}
        <SideColumn name={sides.theirs} text={chunk.theirs} picked={resolution.theirs} onPick={(l) => pick("theirs", l)} />
      </div>
      <textarea
        className="conflict-result"
        spellCheck={false}
        rows={rows}
        value={resolution.text ?? ""}
        placeholder="Not resolved yet: choose a version above, click lines to pick them, or type the result here."
        onChange={(e) => onChange({ text: e.target.value, ours: [], theirs: [] })}
        aria-label={`Result of conflict ${number}`}
      />
    </section>
  );
}

interface ColumnProps {
  name: SideName;
  text: string;
  /** Picked line indexes; with `onPick`, lines can be clicked to pick them. */
  picked?: number[];
  onPick?: (line: number) => void;
}

function SideColumn({ name, text, picked, onPick }: ColumnProps) {
  const lines = splitLines(text);
  return (
    <div className="conflict-side">
      <div className="conflict-side-title" title={name.detail}>
        {name.label}
      </div>
      {lines.length === 0 ? (
        <p className="muted conflict-empty">No lines</p>
      ) : (
        <pre>
          {lines.map((line, i) =>
            onPick ? (
              <button
                key={i}
                className={`conflict-line${picked?.includes(i) ? " picked" : ""}`}
                title={picked?.includes(i) ? "Leave this line out" : "Pick this line for the result"}
                onClick={() => onPick(i)}
              >
                {line.replace(/\r?\n$/, "") || " "}
              </button>
            ) : (
              <span key={i} className="conflict-line">
                {line.replace(/\r?\n$/, "") || " "}
              </span>
            ),
          )}
        </pre>
      )}
    </div>
  );
}
