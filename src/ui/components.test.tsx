/**
 * What the components render for screen readers and the keyboard: names,
 * roles, selected states and the single Tab stop. Rendered to HTML, without a
 * browser; the arrow-key movement itself is tested in keyboard.test.ts.
 */
import type { ReactElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import type { ChangeKind } from "../backend";
import {
  ArrowIcon,
  Button,
  CopyIcon,
  DotIcon,
  Dropdown,
  IconButton,
  IconTabs,
  KindBadge,
  MinusIcon,
  PlusIcon,
  RefreshIcon,
  SwapIcon,
  Segmented,
  SelectList,
  SideBadge,
  Splitter,
  Tabs,
  Tree,
  type TreeItem,
  VirtualList,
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
  // The last column is written out here, not taken from the icons: it fails if
  // an icon's shape changes (Lucide 1.86.0; the dot is filled).
  const symbols: [ChangeKind, ReactElement, string, string][] = [
    ["added", <PlusIcon size={12} />, "added", '<path d="M12 5v14">'],
    ["deleted", <MinusIcon size={12} />, "deleted", 'focusable="false"><path d="M5 12h14"></path></svg>'],
    ["modified", <DotIcon size={12} />, "modified", '<circle cx="12" cy="12" r="6" fill="currentColor">'],
    ["typeChanged", <SwapIcon size={12} />, "type changed", '<path d="M8 3 4 7l4 4">'],
    ["renamed", <ArrowIcon size={12} />, "renamed", '<path d="m12 5 7 7-7 7">'],
    ["copied", <CopyIcon size={12} />, "copied", '<rect width="14" height="14" x="8" y="8" rx="2" ry="2">'],
  ];

  it.each(symbols)(
    "shows %s as its symbol and says the word to screen readers",
    (kind, icon, name, shape) => {
      const markup = html(<KindBadge kind={kind} />);
      expect(markup).toContain(html(icon));
      expect(markup).toContain(shape);
      expect(markup).toContain(`<span class="visually-hidden">${name}</span>`);
      expect(markup).toContain(`title="${name}"`);
    },
  );

  it("gives every kind a different shape", () => {
    const shapes = symbols.map(([, icon]) => html(icon));
    expect(new Set(shapes).size).toBe(symbols.length);
  });

  // "A" already means side A (T137): the only visible content is the symbol.
  it("shows no letters, only the symbol, hidden from screen readers", () => {
    for (const [kind, , name] of symbols) {
      const visible = html(<KindBadge kind={kind} />).replace(
        `<span class="visually-hidden">${name}</span>`,
        "",
      );
      expect(visible.replace(/<[^>]*>/g, "")).toBe("");
      expect(visible).toMatch(/<svg[^>]*aria-hidden="true"/);
    }
  });

  it("uses one colour for modified and type changed, one for renamed and copied", () => {
    expect(html(<KindBadge kind="typeChanged" />)).toContain("kind-modified");
    expect(html(<KindBadge kind="copied" />)).toContain("kind-renamed");
  });
});

describe("SideBadge", () => {
  it("has the side's colour class", () => {
    expect(html(<SideBadge side="B" />)).toContain("side-b");
  });

  it("has a tooltip only when given one", () => {
    expect(html(<SideBadge side="A" title="Ignored in A only" />)).toContain('title="Ignored in A only"');
    expect(html(<SideBadge side="A" />)).not.toContain("title=");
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

  it("leaves the Tab order when disabled or without options", () => {
    for (const markup of [render({ disabled: true }), render({ options: [] })]) {
      const combo = /<div[^>]*role="combobox"[^>]*>/.exec(markup)?.[0] ?? "";
      expect(combo).toContain('tabindex="-1"');
      expect(combo).toContain('aria-disabled="true"');
    }
  });

  it("keeps the leading badge outside the combobox, hidden from screen readers", () => {
    const markup = render({ leading: <SideBadge side="A" /> });
    const combo = /<div[^>]*role="combobox"[^>]*>([\s\S]*?)<\/div>/.exec(markup)?.[1] ?? "";
    expect(combo).not.toContain("side-badge");
    expect(markup).toMatch(/<span class="dropdown-leading" aria-hidden="true"><span class="badge side-badge/);
  });

  it("lists groups together even when their options come mixed", () => {
    const mixed = [
      { key: "1", label: "one", group: "G1" },
      { key: "2", label: "two", group: "G2" },
      { key: "3", label: "three", group: "G1" },
    ];
    const markup = render({ options: mixed, value: "3" });
    const labels = [...markup.matchAll(/dropdown-option-label">([^<]+)</g)].map((m) => m[1]);
    expect(labels).toEqual(["one", "three", "two"]);
    // Option ids follow the shown order, as the keys do.
    expect(markup).toMatch(/id="[^"]*-option-1"[^>]*title="three"/);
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

describe("Tree", () => {
  const rows: TreeItem[] = [
    { key: "d:a", depth: 0, parent: null, position: 1, siblings: 2, open: true },
    { key: "d:a/b", depth: 1, parent: "d:a", position: 1, siblings: 2, open: false },
    { key: "f:a/c.ts", depth: 1, parent: "d:a", position: 2, siblings: 2, open: null },
    { key: "f:d.ts", depth: 0, parent: null, position: 2, siblings: 2, open: null },
  ];
  const ignored: TreeItem = {
    key: "i:x.log",
    depth: 0,
    parent: null,
    position: 3,
    siblings: 3,
    open: null,
    disabled: true,
  };
  const tree = (selectedKey: string | undefined, shown = rows) =>
    html(
      <Tree
        label="Changed files"
        rows={shown}
        selectedKey={selectedKey}
        onSelect={() => {}}
        onToggle={() => {}}
        renderRow={(row) => row.key}
      />,
    );

  it("is a named tree whose folders say whether they are open", () => {
    const markup = tree("f:a/c.ts");
    expect(markup).toContain('role="tree"');
    expect(markup).toContain('aria-label="Changed files"');
    expect([...markup.matchAll(/aria-expanded="(\w+)"/g)].map((m) => m[1])).toEqual([
      "true",
      "false",
    ]);
  });

  it("selects one file; folders have no selected state", () => {
    const markup = tree("f:a/c.ts");
    expect(markup.match(/aria-selected="true"/g)).toHaveLength(1);
    expect(markup.match(/aria-selected="false"/g)).toHaveLength(1);
  });

  it("says each row's level and place among its folder's rows", () => {
    const markup = tree(undefined);
    expect([...markup.matchAll(/aria-level="(\d)"/g)].map((m) => m[1])).toEqual([
      "1",
      "2",
      "2",
      "1",
    ]);
    expect(markup).toContain('aria-setsize="2" aria-posinset="2"');
  });

  it("has one Tab stop: the selected file, else the first row", () => {
    expect(tabIndexes(tree("f:d.ts"), "treeitem")).toEqual(["-1", "-1", "-1", "0"]);
    expect(tabIndexes(tree(undefined), "treeitem")).toEqual(["0", "-1", "-1", "-1"]);
  });

  it("says a disabled leaf is disabled, with no selected state (it can't be selected)", () => {
    const markup = tree("f:d.ts", [...rows, ignored]);
    const disabled = markup.match(/<li[^>]*aria-disabled="true"[^>]*>/g) ?? [];
    expect(disabled).toHaveLength(1);
    expect(disabled[0]).not.toContain("aria-selected");
    // The two files still say whether they are selected.
    expect(markup.match(/aria-selected="(true|false)"/g)).toHaveLength(2);
    expect(tree("f:d.ts")).not.toContain("aria-disabled");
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

describe("IconTabs", () => {
  const tabs = [
    { id: "files", icon: <PlusIcon />, name: "Files" },
    { id: "history", icon: <MinusIcon />, name: "History" },
    { id: "prs", icon: <DotIcon />, name: "Pull requests", disabled: true, disabledNote: "coming later" },
  ];
  const render = (selectedId = "history") =>
    html(
      <IconTabs
        label="Views"
        tabs={tabs}
        selectedId={selectedId}
        onSelect={() => {}}
        controls="panel"
        idPrefix="v"
      />,
    );

  it("is a vertical tab list with one Tab stop, on the selected tab", () => {
    const markup = render();
    expect(markup).toMatch(/role="tablist" aria-label="Views" aria-orientation="vertical"/);
    expect(tabIndexes(markup, "tab")).toEqual(["-1", "0", "-1"]);
    expect(markup.match(/aria-selected="(true|false)"/g)).toEqual([
      'aria-selected="false"',
      'aria-selected="true"',
      'aria-selected="false"',
    ]);
  });

  it("names each tab for screen readers and in its tooltip, and links the enabled ones to the panel", () => {
    const markup = render();
    expect(markup).toMatch(/id="v-tab-files" aria-label="Files" title="Files"/);
    expect(markup).toContain('aria-label="Pull requests (coming later)"');
    expect(markup.match(/aria-controls="panel"/g)).toHaveLength(2);
    expect(markup).not.toMatch(/id="v-tab-prs"[^>]*aria-controls/);
  });

  it("shows a disabled tab, never selected", () => {
    const markup = render("prs");
    expect(markup).toMatch(/aria-selected="false" aria-disabled="true"/);
    // Nothing selected: the first tab keeps the Tab stop.
    expect(tabIndexes(markup, "tab")).toEqual(["0", "-1", "-1"]);
  });
});

describe("VirtualList", () => {
  const items = Array.from({ length: 5_000 }, (_, i) => `item ${i}`);
  const render = (selectedKey: string | undefined, more = false, footer?: string) =>
    html(
      <VirtualList
        label="Commits"
        items={items}
        rowHeight={48}
        itemKey={(item) => item}
        selectedKey={selectedKey}
        onSelect={() => {}}
        renderRow={(item) => item}
        footer={footer}
        more={more}
      />,
    );
  const options = (markup: string) => [...markup.matchAll(/<div[^>]*role="option"[^>]*>/g)].map((m) => m[0]);

  it("draws only a few rows of thousands, placed by their index", () => {
    const markup = render(undefined);
    // Not measured yet (no layout here): the first row and the extra ones.
    expect(options(markup)).toHaveLength(9);
    expect(markup).toContain('style="height:240000px"');
    expect(markup).toContain('style="top:96px;height:48px"');
    expect(markup).toMatch(/role="listbox" aria-label="Commits" tabindex="0"/);
  });

  it("names the selected row, drawn even when out of view", () => {
    const markup = render("item 4000");
    const row = options(markup).find((o) => o.includes('aria-selected="true"'));
    expect(row).toContain('aria-posinset="4001"');
    expect(row).toContain('style="top:192000px;height:48px"');
    const rowId = /id="([^"]+)"/.exec(row ?? "")?.[1];
    expect(markup).toContain(`aria-activedescendant="${rowId}"`);
    expect(row).toContain("selected active");
    expect(markup).toContain('class="virtual-list has-active"');
    expect(options(markup)).toHaveLength(10);
  });

  it("has no active row before a selection or a Tab into it", () => {
    const markup = render(undefined);
    expect(markup).not.toContain("aria-activedescendant");
    expect(markup).not.toContain("has-active");
  });

  it("says the size is unknown while more may come", () => {
    expect(options(render(undefined))[0]).toContain('aria-setsize="5000"');
    expect(options(render(undefined, true))[0]).toContain('aria-setsize="-1"');
  });

  it("has no Tab stop when empty", () => {
    expect(
      html(
        <VirtualList
          label="Commits"
          items={[]}
          rowHeight={48}
          itemKey={(item: string) => item}
          selectedKey={undefined}
          onSelect={() => {}}
          renderRow={(item) => item}
          footer="Loading…"
        />,
      ),
    ).toMatch(/tabindex="-1"[^>]*>.*aria-hidden="true"[^>]*>Loading…/);
  });
});

describe("Segmented", () => {
  const options = [
    { key: "changed", label: "Changed" },
    { key: "all", label: "All", title: "Show all files" },
  ] as const;
  const render = (value: "changed" | "all") =>
    html(<Segmented label="Files shown" options={options} value={value} onChange={() => {}} />);

  it("is a radio group with the option that is on checked", () => {
    const markup = render("all");
    expect(markup).toContain('role="radiogroup" aria-label="Files shown"');
    expect(markup).toMatch(/role="radio" aria-checked="false"[^>]*>Changed</);
    expect(markup).toMatch(/role="radio" aria-checked="true"[^>]*title="Show all files"[^>]*>All</);
  });

  it("has one Tab stop, on the option that is on", () => {
    expect(tabIndexes(render("changed"), "radio")).toEqual(["0", "-1"]);
    expect(tabIndexes(render("all"), "radio")).toEqual(["-1", "0"]);
  });
});

describe("Splitter", () => {
  const render = (share: number) =>
    html(
      <Splitter
        share={share}
        limits={{ width: 1000, minPane: 100 }}
        onReset={() => {}}
        onChange={() => {}}
        label="Width of A and B"
        controls="pane-a"
        valueText={(percent) => `A ${percent}%, B ${100 - percent}%`}
      />,
    );

  it("is a focusable vertical separator with a name and the pane it controls", () => {
    const markup = render(0.5);
    expect(markup).toContain('role="separator"');
    expect(markup).toContain('aria-orientation="vertical"');
    expect(markup).toContain('aria-label="Width of A and B"');
    expect(markup).toContain('aria-controls="pane-a"');
    expect(tabIndexes(markup, "separator")).toEqual(["0"]);
  });

  it("can split panes one above the other", () => {
    const markup = html(
      <Splitter
        share={0.25}
        limits={{ width: 400, minPane: 100 }}
        onReset={() => {}}
        onChange={() => {}}
        label="Height of the commit list"
        controls="history"
        orientation="horizontal"
      />,
    );
    expect(markup).toContain('aria-orientation="horizontal"');
    expect(markup).toContain('class="splitter splitter-horizontal"');
    // Centred on the line at 100 px: 8 px tall, from 96 px.
    expect(markup).toContain("top:96px;height:8px");
  });

  it("gives its value as the first pane's percent, within the minimum widths", () => {
    const markup = render(0.3);
    expect(markup).toContain('aria-valuenow="30"');
    expect(markup).toContain('aria-valuemin="10"');
    expect(markup).toContain('aria-valuemax="90"');
    expect(markup).toContain('aria-valuetext="A 30%, B 70%"');
  });
});
