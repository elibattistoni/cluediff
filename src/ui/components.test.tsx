/**
 * What the components render for screen readers and the keyboard: names,
 * roles, selected states and the single Tab stop. Rendered to HTML, without a
 * browser; the arrow-key movement itself is tested in keyboard.test.ts.
 */
import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import {
  Button,
  Dropdown,
  IconButton,
  KindBadge,
  Picker,
  RefreshIcon,
  SelectList,
  SideBadge,
  Tabs,
} from ".";

const html = (node: React.ReactNode) => renderToStaticMarkup(node);

/** The tabindex of each element with the given role, in order. */
function tabIndexes(markup: string, role: string): string[] {
  const re = new RegExp(`<[^>]*role="${role}"[^>]*>`, "g");
  return [...markup.matchAll(re)].map((m) => /tabindex="(-?\d)"/.exec(m[0])?.[1] ?? "none");
}

describe("Button", () => {
  it("is a plain button, not a form submit", () => {
    expect(html(<Button>Open</Button>)).toContain('type="button"');
  });

  it("says whether a toggle is on", () => {
    expect(html(<Button pressed>Wrap lines</Button>)).toContain('aria-pressed="true"');
    expect(html(<Button pressed={false}>Wrap lines</Button>)).toContain('aria-pressed="false"');
    expect(html(<Button>Open</Button>)).not.toContain("aria-pressed");
  });
});

describe("IconButton", () => {
  it("has a name and a tooltip, and hides the icon from screen readers", () => {
    const markup = html(<IconButton icon={<RefreshIcon />} label="Refresh" />);
    expect(markup).toContain('aria-label="Refresh"');
    expect(markup).toContain('title="Refresh"');
    expect(markup).toContain('aria-hidden="true"');
  });
});

describe("KindBadge", () => {
  it("shows the letter and says the full word to screen readers", () => {
    const markup = html(<KindBadge kind="typeChanged" />);
    expect(markup).toContain('<span aria-hidden="true">T</span>');
    expect(markup).toContain('<span class="visually-hidden">type changed</span>');
  });

  it("uses one colour for M and T, one for R and C", () => {
    expect(html(<KindBadge kind="typeChanged" />)).toContain("kind-modified");
    expect(html(<KindBadge kind="copied" />)).toContain("kind-renamed");
  });
});

describe("SideBadge", () => {
  it("has the side's colour class", () => {
    expect(html(<SideBadge side="B" />)).toContain("side-b");
  });
});

describe("Picker", () => {
  it("names the select", () => {
    const markup = html(
      <Picker label="Side A" value="x" onChange={() => {}}>
        <option value="x">main</option>
      </Picker>,
    );
    expect(markup).toMatch(/<select[^>]*aria-label="Side A"/);
  });
});

describe("Dropdown", () => {
  const options = [
    { key: "wt:/a", label: "main · app", group: "Worktrees" },
    { key: "rev:main", label: "main", group: "Local branches" },
    { key: "rev:dev", label: "dev", group: "Local branches" },
  ];
  const render = (props: Partial<Parameters<typeof Dropdown>[0]> = {}) =>
    html(
      <Dropdown label="Side A" options={options} value="rev:main" onChange={() => {}} {...props} />,
    );

  it("is a named, closed combobox that controls its listbox", () => {
    const markup = render();
    const combo = /<div[^>]*role="combobox"[^>]*>/.exec(markup)?.[0] ?? "";
    expect(combo).toContain('aria-label="Side A"');
    expect(combo).toContain('aria-expanded="false"');
    expect(combo).toContain('aria-haspopup="listbox"');
    expect(combo).toContain('tabindex="0"');
    expect(combo).not.toContain("aria-activedescendant");
    const listId = /aria-controls="([^"]+)"/.exec(combo)?.[1];
    expect(markup).toMatch(new RegExp(`<ul id="${listId}"[^>]*role="listbox"[^>]*hidden`));
  });

  it("shows the picked option's label, else the placeholder", () => {
    expect(render()).toMatch(/class="dropdown-value">main</);
    expect(render({ value: undefined, placeholder: "Loading…" })).toContain(
      'class="dropdown-value placeholder">Loading…<',
    );
  });

  it("lists every option once, in named groups", () => {
    const markup = render();
    expect(markup.match(/role="option"/g)).toHaveLength(3);
    const groups = [...markup.matchAll(/role="group" aria-labelledby="([^"]+)"/g)];
    expect(groups).toHaveLength(2);
    for (const [, nameId] of groups) {
      expect(markup).toMatch(new RegExp(`id="${nameId}"[^>]*>(Worktrees|Local branches)<`));
    }
  });

  it("marks the picked option with a check", () => {
    const markup = render();
    expect(markup.match(/dropdown-option picked/g)).toHaveLength(1);
    expect(markup.match(/<svg/g)).toHaveLength(2); // the check and the chevron
  });

  it("leaves the Tab order when disabled", () => {
    const combo = /<div[^>]*role="combobox"[^>]*>/.exec(render({ disabled: true }))?.[0] ?? "";
    expect(combo).toContain('tabindex="-1"');
    expect(combo).toContain('aria-disabled="true"');
  });
});

describe("SelectList", () => {
  const items = ["a.ts", "b.ts", "c.ts"];
  const list = (selectedKey: string | undefined) =>
    html(
      <SelectList
        label="Changed files"
        items={items}
        itemKey={(i) => i}
        selectedKey={selectedKey}
        onSelect={() => {}}
        renderItem={(i) => i}
      />,
    );

  it("is a named listbox with one selected option", () => {
    const markup = list("b.ts");
    expect(markup).toContain('role="listbox"');
    expect(markup).toContain('aria-label="Changed files"');
    expect(markup.match(/aria-selected="true"/g)).toHaveLength(1);
  });

  it("has one Tab stop, on the selected row", () => {
    expect(tabIndexes(list("b.ts"), "option")).toEqual(["-1", "0", "-1"]);
  });

  it("puts the Tab stop on the first row when nothing is selected", () => {
    expect(tabIndexes(list(undefined), "option")).toEqual(["0", "-1", "-1"]);
  });
});

describe("Tabs", () => {
  const tabs = [
    { id: "one", label: "One", content: "First" },
    { id: "two", label: "Two", content: "Second" },
  ];
  const render = () =>
    html(<Tabs label="Views" tabs={tabs} selectedId="two" onSelect={() => {}} />);

  it("marks the selected tab and shows only its content", () => {
    const markup = render();
    expect(markup).toContain('role="tablist"');
    expect(markup).toMatch(/role="tab"[^>]*aria-selected="true"[^>]*>Two</);
    expect(markup).toContain("Second");
    expect(markup).not.toContain("First");
  });

  it("has one Tab stop on the row, on the selected tab", () => {
    expect(tabIndexes(render(), "tab")).toEqual(["-1", "0"]);
  });

  it("gives each tab its own panel, and shows only the selected one", () => {
    const markup = render();
    const tabs = [...markup.matchAll(/role="tab" id="([^"]+)"[^>]*aria-controls="([^"]+)"/g)];
    expect(tabs).toHaveLength(2);
    expect(new Set(tabs.map((t) => t[2])).size).toBe(2);
    for (const [, tabId, panelId] of tabs) {
      expect(markup).toMatch(
        new RegExp(`role="tabpanel" id="${panelId}" aria-labelledby="${tabId}"`),
      );
    }
    const panels = [...markup.matchAll(/<div[^>]*role="tabpanel"[^>]*>/g)].map((m) => m[0]);
    expect(panels.map((p) => p.includes("hidden"))).toEqual([true, false]);
  });
});
