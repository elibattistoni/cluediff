import { describe, expect, it } from "vitest";
import { createBackend, selectBackendKind } from "./index";

describe("selectBackendKind", () => {
  it("uses Tauri inside the desktop app", () => {
    expect(selectBackendKind(undefined, true)).toBe("tauri");
  });

  it("uses the demo in a plain browser", () => {
    expect(selectBackendKind(undefined, false)).toBe("demo");
  });

  it("lets VITE_BACKEND force the demo", () => {
    expect(selectBackendKind("demo", true)).toBe("demo");
  });

  it("can't force Tauri in a plain browser", () => {
    expect(selectBackendKind("tauri", false)).toBe("demo");
  });

  it("ignores unknown VITE_BACKEND values", () => {
    expect(selectBackendKind("nope", false)).toBe("demo");
  });
});

describe("demo backend", () => {
  it("returns fake data without Tauri", async () => {
    const backend = createBackend("demo");
    expect(backend.kind).toBe("demo");
    expect(await backend.gitVersion()).toMatch(/^git version /);
  });
});
