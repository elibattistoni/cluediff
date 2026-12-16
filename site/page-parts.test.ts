/** What site/check-pages.mjs reads from the built pages (CD-442). */
import { describe, expect, it } from "vitest";
// @ts-expect-error a JavaScript module without types
import { addsInlineStyle, importsOf, tagsOf, withoutComments } from "./page-parts.mjs";

type Tag = { name: string; attributes: Map<string, string>; text: string; end: number };
const tags = tagsOf as (html: string) => Tag[];

describe("the files a script imports", () => {
  it.each([
    ['import"./a.js"', ["./a.js"]],
    ['import{a}from"https://example.com/widget";a()', ["https://example.com/widget"]],
    ['export*from"./b.mjs";export{c}from"./c.js"', ["./b.mjs", "./c.js"]],
    ['import("https://example.com/x.js#v1")', ["https://example.com/x.js#v1"]],
    ["()=>import(`./d.js`)", ["./d.js"]],
    ["import(name)", [null]],
  ])("%s", (code, files) => {
    expect(importsOf(code)).toEqual(files);
  });

  it("doesn't take code shown as text for an import", () => {
    expect(importsOf('const t=`import { client } from "./client.js";`;const u="import(\\"./x.js\\")"')).toEqual([]);
  });
});

describe("the tags of a page", () => {
  it("a > in quotes doesn't end a tag, and an address in a title isn't the script's", () => {
    const [button, script] = tags(`<button title="a > b" onclick="go()">x</button><script title='src="/assets/a.js"' src="/demo/b.js"></script>`);
    expect([...button.attributes.keys()]).toEqual(["title", "onclick"]);
    expect(script.attributes.get("src")).toBe("/demo/b.js");
  });

  it("reads every way to quote, in any case, and keeps the first of two", () => {
    const [link] = tags("<LINK REL='modulepreload' href=/a.js href=/b.js crossorigin>");
    expect(link.name).toBe("link");
    expect([...link.attributes]).toEqual([["rel", "modulepreload"], ["href", "/a.js"], ["crossorigin", ""]]);
  });

  it("comment marks in quotes don't hide the tags between them", () => {
    const shown = `<i title="<!--"></i><button onclick="go()">x</button><i title='-->'></i>`;
    expect(withoutComments(`a<!-- <script> -->b${shown}`)).toBe(`ab${shown}`);
  });

  it("finds a style in the HTML a script adds, however it's written", () => {
    for (const code of ['`<p style="a">`', '`<p style = "a">`', '"<p style=\\"a\\">"']) expect(addsInlineStyle(code)).toBe(true);
    expect(addsInlineStyle('e.style.top="1px";e.style="x"')).toBe(false);
  });
});
