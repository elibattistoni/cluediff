/**
 * The page draws icons from Lucide (some derived from Feather). Their licences ask that
 * the notice go with every copy, so the site ships site/public/icons-LICENSE.txt, a copy
 * of the app's src/ui/icons-LICENSE.txt. This test keeps the two the same.
 */
// @ts-expect-error type error without @types/node package (as in vite.config.ts)
import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

const read = (path: string) => readFileSync(new URL(path, import.meta.url), "utf8");

describe("icons licence notice", () => {
  it("is the app's notice, unchanged", () => {
    expect(read("./public/icons-LICENSE.txt")).toBe(read("../src/ui/icons-LICENSE.txt"));
  });
});
