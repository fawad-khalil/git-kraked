import type { ConflictChunk, WorkingStatus } from "../api";

/** How one conflict is resolved: its result text, or null while undecided. */
export interface Resolution {
  text: string | null;
  /** Lines picked one by one from each side, by index; the result follows them until edited by hand. */
  ours: number[];
  theirs: number[];
}

export const unresolved = (): Resolution => ({ text: null, ours: [], theirs: [] });

/** Splits text into lines, each keeping its line ending, so joining them gives the text back. */
export function splitLines(text: string): string[] {
  if (!text) return [];
  const lines = text.match(/[^\n]*\n|[^\n]+$/g) ?? [];
  return lines;
}

/** Joins two texts, adding a line break between them if the first one doesn't end with one. */
export function joinTexts(first: string, second: string): string {
  if (!first || !second || first.endsWith("\n")) return first + second;
  return `${first}\n${second}`;
}

/** The result of picking lines: the picked lines of ours in order, then the picked lines of theirs. */
export function pickedText(ours: string, theirs: string, picked: { ours: number[]; theirs: number[] }): string {
  const take = (text: string, indexes: number[]) => {
    const keep = new Set(indexes);
    return splitLines(text)
      .filter((_, i) => keep.has(i))
      .join("");
  };
  return joinTexts(take(ours, picked.ours), take(theirs, picked.theirs));
}

/** Toggles line `index` in a sorted list of picked lines. */
export function toggleLine(picked: number[], index: number): number[] {
  return picked.includes(index) ? picked.filter((i) => i !== index) : [...picked, index].sort((a, b) => a - b);
}

/** The whole file with every conflict resolved, or null while any is undecided. */
export function assemble(chunks: ConflictChunk[], resolutions: Resolution[]): string | null {
  let out = "";
  let conflict = 0;
  for (const chunk of chunks) {
    if (chunk.kind === "same") {
      out = joinTexts(out, chunk.text);
    } else {
      const text = resolutions[conflict++]?.text;
      if (text == null) return null;
      out = joinTexts(out, text);
    }
  }
  return out;
}

export interface SideName {
  /** Short name for buttons, e.g. "Ours" or "Mine". */
  label: string;
  /** What that version is, for tooltips. */
  detail: string;
}

/**
 * What Git's "ours" and "theirs" mean right now. In a rebase they're reversed from what
 * people expect: "ours" is the branch being rebased onto and "theirs" is your own commit.
 */
export function sideNames(status: WorkingStatus): { ours: SideName; theirs: SideName } {
  if (status.rebase)
    return {
      ours: { label: "Upstream", detail: `the version from ${status.rebase.onto ?? "the branch you're rebasing onto"}` },
      theirs: { label: "Mine", detail: "the version from your commit being replayed" },
    };
  return {
    ours: { label: "Ours", detail: "the current branch's version" },
    theirs: {
      label: "Theirs",
      detail: status.cherryPicking ? "the picked commit's version" : "the merged branch's version",
    },
  };
}
