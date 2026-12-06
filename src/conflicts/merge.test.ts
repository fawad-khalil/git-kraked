import { describe, expect, it } from "vitest";
import type { ConflictChunk } from "../api";
import { assemble, joinTexts, pickedText, splitLines, toggleLine, unresolved } from "./merge";

describe("splitLines", () => {
  it("keeps line endings so the lines join back into the text", () => {
    expect(splitLines("a\nb\r\nc")).toEqual(["a\n", "b\r\n", "c"]);
    expect(splitLines("a\n")).toEqual(["a\n"]);
    expect(splitLines("")).toEqual([]);
  });
});

describe("joinTexts", () => {
  it("adds a line break only when the first text lacks one", () => {
    expect(joinTexts("a\n", "b\n")).toBe("a\nb\n");
    expect(joinTexts("a", "b\n")).toBe("a\nb\n");
    expect(joinTexts("", "b")).toBe("b");
    expect(joinTexts("a", "")).toBe("a");
  });
});

describe("pickedText", () => {
  it("takes the picked lines of ours, then of theirs", () => {
    expect(pickedText("o1\no2\n", "t1\nt2\n", { ours: [1], theirs: [0, 1] })).toBe("o2\nt1\nt2\n");
    expect(pickedText("o1\n", "t1\n", { ours: [], theirs: [] })).toBe("");
  });
});

describe("toggleLine", () => {
  it("adds in order and removes", () => {
    expect(toggleLine([2], 0)).toEqual([0, 2]);
    expect(toggleLine([0, 2], 2)).toEqual([0]);
  });
});

describe("assemble", () => {
  const chunks: ConflictChunk[] = [
    { kind: "same", text: "top\n" },
    { kind: "conflict", ours: "o\n", base: "b\n", theirs: "t\n" },
    { kind: "same", text: "bottom\n" },
  ];

  it("is null until every conflict is resolved", () => {
    expect(assemble(chunks, [unresolved()])).toBeNull();
  });

  it("puts the resolutions between the agreed parts", () => {
    expect(assemble(chunks, [{ ...unresolved(), text: "mine" }])).toBe("top\nmine\nbottom\n");
    expect(assemble(chunks, [{ ...unresolved(), text: "" }])).toBe("top\nbottom\n");
  });
});
