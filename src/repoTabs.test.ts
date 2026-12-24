import { describe, expect, it } from "vitest";
import type { PickedRepo, RepoId } from "./backend";
import {
  NO_TABS,
  type RepoTabs,
  type TabKeyEvent,
  fromOpen,
  onMac,
  oneAtATime,
  tabKey,
  tabShortcutLabel,
  windowKey,
  withClosed,
  withPicked,
} from "./repoTabs";

const repo = (n: number): PickedRepo => ({ id: `repo-${n}` as RepoId, path: `/work/r${n}` });
const [r1, r2, r3] = [repo(1), repo(2), repo(3)];
const ids = (state: RepoTabs) => state.tabs.map((tab) => tab.id);

describe("fromOpen", () => {
  it("shows the tab shown last", () => {
    expect(fromOpen({ repos: [r1, r2], shown: r2.id })).toEqual({ tabs: [r1, r2], shown: r2.id });
  });

  it("shows the first tab when none, or one no longer open, was shown", () => {
    expect(fromOpen({ repos: [r1, r2], shown: null }).shown).toBe(r1.id);
    expect(fromOpen({ repos: [r1, r2], shown: r3.id }).shown).toBe(r1.id);
  });

  it("shows nothing without tabs", () => {
    expect(fromOpen({ repos: [], shown: null })).toEqual(NO_TABS);
  });
});

describe("withPicked", () => {
  it("opens a new folder in a new last tab, shown", () => {
    const state = withPicked(withPicked(NO_TABS, r1), r2);
    expect(ids(state)).toEqual([r1.id, r2.id]);
    expect(state.shown).toBe(r2.id);
  });

  it("shows the tab of a folder already open, in its place", () => {
    const state = withPicked({ tabs: [r1, r2], shown: r2.id }, r1);
    expect(ids(state)).toEqual([r1.id, r2.id]);
    expect(state.shown).toBe(r1.id);
    expect(state.tabs[0]).toBe(r1);
  });

  it("puts a tab in the place of the one it replaces", () => {
    const state = withPicked({ tabs: [r1, r2], shown: r2.id }, { ...r3, replaces: r1.id });
    expect(ids(state)).toEqual([r3.id, r2.id]);
    expect(state.shown).toBe(r3.id);
    // Heard of the new tab first (another program opened it too).
    const both = withPicked({ tabs: [r1, r2], shown: r2.id }, r3);
    expect(ids(withPicked(both, { ...r3, replaces: r1.id }))).toEqual([r2.id, r3.id]);
    // Already closed: at the end, as any other.
    expect(ids(withPicked({ tabs: [r2], shown: r2.id }, { ...r3, replaces: r1.id }))).toEqual([r2.id, r3.id]);
  });
});

describe("withClosed", () => {
  const three: RepoTabs = { tabs: [r1, r2, r3], shown: r2.id };

  it("shows the tab after the closed one, else the one before", () => {
    expect(withClosed(three, r2.id)).toEqual({ tabs: [r1, r3], shown: r3.id });
    expect(withClosed({ ...three, shown: r3.id }, r3.id)).toEqual({ tabs: [r1, r2], shown: r2.id });
  });

  it("keeps the tab shown when another one closes", () => {
    expect(withClosed(three, r1.id)).toEqual({ tabs: [r2, r3], shown: r2.id });
  });

  it("leaves no tab shown after the last one", () => {
    expect(withClosed({ tabs: [r1], shown: r1.id }, r1.id)).toEqual(NO_TABS);
  });

  it("ignores a tab that isn't open", () => {
    expect(withClosed(three, repo(9).id)).toBe(three);
  });
});

describe("tabKey", () => {
  const press = (keys: Partial<TabKeyEvent>): TabKeyEvent => ({
    key: "",
    code: "",
    ctrlKey: false,
    metaKey: false,
    shiftKey: false,
    altKey: false,
    ...keys,
  });
  const ctrlTab = press({ key: "Tab", code: "Tab", ctrlKey: true });
  const ctrlShiftTab = press({ key: "Tab", code: "Tab", ctrlKey: true, shiftKey: true });

  it("moves to the next tab and the one before with Ctrl+Tab, wrapping, on every system", () => {
    for (const mac of [true, false]) {
      expect(tabKey(ctrlTab, mac, 3, 0)).toBe(1);
      expect(tabKey(ctrlTab, mac, 3, 2)).toBe(0);
      expect(tabKey(ctrlShiftTab, mac, 3, 0)).toBe(2);
      expect(tabKey(ctrlShiftTab, mac, 3, 1)).toBe(0);
    }
  });

  it("goes to a tab by its number with ⌘ on a Mac, Ctrl elsewhere; 9 is the last", () => {
    const digit = (n: number, keys: Partial<TabKeyEvent>) => press({ key: String(n), code: `Digit${n}`, ...keys });
    expect(tabKey(digit(2, { metaKey: true }), true, 3, 0)).toBe(1);
    expect(tabKey(digit(2, { ctrlKey: true }), false, 3, 0)).toBe(1);
    expect(tabKey(digit(9, { metaKey: true }), true, 3, 0)).toBe(2);
    // The other system's key does nothing.
    expect(tabKey(digit(2, { ctrlKey: true }), true, 3, 0)).toBeNull();
    expect(tabKey(digit(2, { metaKey: true }), false, 3, 0)).toBeNull();
    // A number past the tabs does nothing.
    expect(tabKey(digit(5, { metaKey: true }), true, 3, 0)).toBeNull();
  });

  it("reads where the key is, not its character (e.g. a French keyboard's & is 1)", () => {
    expect(tabKey(press({ key: "&", code: "Digit1", metaKey: true }), true, 3, 2)).toBe(0);
  });

  it("moves with ⌘⇧] and ⌘⇧[ on a Mac", () => {
    const right = press({ key: "}", code: "BracketRight", metaKey: true, shiftKey: true });
    const left = press({ key: "{", code: "BracketLeft", metaKey: true, shiftKey: true });
    expect(tabKey(right, true, 3, 2)).toBe(0);
    expect(tabKey(left, true, 3, 0)).toBe(2);
    expect(tabKey({ ...right, metaKey: false, ctrlKey: true }, false, 3, 0)).toBeNull();
  });

  it("leaves other keys alone", () => {
    expect(tabKey(press({ key: "Tab", code: "Tab" }), true, 3, 0)).toBeNull();
    expect(tabKey(press({ key: "1", code: "Digit1" }), true, 3, 0)).toBeNull();
    expect(tabKey(press({ key: "1", code: "Digit1", metaKey: true, altKey: true }), true, 3, 0)).toBeNull();
    expect(tabKey(press({ key: "!", code: "Digit1", metaKey: true, shiftKey: true }), true, 3, 0)).toBeNull();
    expect(tabKey(ctrlTab, true, 0, -1)).toBeNull();
  });
});

describe("tab labels", () => {
  it("tells a Mac by its platform name", () => {
    expect(onMac("MacIntel")).toBe(true);
    expect(onMac("Win32")).toBe(false);
    expect(onMac("Linux x86_64")).toBe(false);
  });

  it("names the shortcut of the first eight tabs", () => {
    expect(tabShortcutLabel(0, true)).toBe("⌘1");
    expect(tabShortcutLabel(7, false)).toBe("Ctrl+8");
    expect(tabShortcutLabel(8, true)).toBeNull();
  });
});

describe("oneAtATime", () => {
  it("runs each call after the one before, even a slow or failed one", async () => {
    const inOrder = oneAtATime();
    const log: string[] = [];
    let finishClose!: () => void;
    const close = inOrder(
      () =>
        new Promise<void>((_, reject) => {
          log.push("close starts");
          finishClose = () => {
            log.push("close ends");
            reject(new Error("couldn't save"));
          };
        }),
    );
    const showNext = inOrder(async () => void log.push("show next"));
    const clicked = inOrder(async () => void log.push("show clicked"));
    await Promise.resolve();
    expect(log).toEqual(["close starts"]);
    finishClose();
    await expect(close).rejects.toThrow("couldn't save");
    await Promise.all([showNext, clicked]);
    expect(log).toEqual(["close starts", "close ends", "show next", "show clicked"]);
  });
});

describe("windowKey", () => {
  const press = (keys: Partial<TabKeyEvent>): TabKeyEvent => ({
    key: "",
    code: "",
    ctrlKey: false,
    metaKey: false,
    shiftKey: false,
    altKey: false,
    ...keys,
  });

  it("reads ⌘W and ⌘R on a Mac, Ctrl+W and Ctrl+R elsewhere", () => {
    expect(windowKey(press({ key: "w", code: "KeyW", metaKey: true }), true)).toBe("close tab");
    expect(windowKey(press({ key: "r", code: "KeyR", metaKey: true }), true)).toBe("refresh");
    expect(windowKey(press({ key: "w", code: "KeyW", ctrlKey: true }), false)).toBe("close tab");
    expect(windowKey(press({ key: "R", code: "KeyR", ctrlKey: true }), false)).toBe("refresh");
  });

  it("follows the letter the key types, not where the key is", () => {
    // AZERTY: W is where QWERTY has Z.
    expect(windowKey(press({ key: "w", code: "KeyZ", metaKey: true }), true)).toBe("close tab");
    expect(windowKey(press({ key: "z", code: "KeyW", metaKey: true }), true)).toBeNull();
  });

  it("leaves other keys alone: the other system's key, Shift (⌘⇧W closes the window), Alt, plain letters", () => {
    expect(windowKey(press({ key: "w", ctrlKey: true }), true)).toBeNull();
    expect(windowKey(press({ key: "w", metaKey: true }), false)).toBeNull();
    expect(windowKey(press({ key: "W", metaKey: true, shiftKey: true }), true)).toBeNull();
    expect(windowKey(press({ key: "r", metaKey: true, altKey: true }), true)).toBeNull();
    expect(windowKey(press({ key: "w", metaKey: true, ctrlKey: true }), true)).toBeNull();
    expect(windowKey(press({ key: "w" }), true)).toBeNull();
    expect(windowKey(press({ key: "t", metaKey: true }), true)).toBeNull();
  });
});
