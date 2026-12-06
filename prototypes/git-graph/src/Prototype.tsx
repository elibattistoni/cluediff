import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { Commit } from "../../../src/backend";
import { visibleText } from "../../../src/compare";
import { COMMIT_ROW_HEIGHT, HISTORY_PAGE, fullDate, relativeDate } from "../../../src/history";
import { Button, VirtualList } from "../../../src/ui";
import { wantsMore } from "../../../src/ui/virtualListState";
import "../../../src/App.css";
import { GraphCell, LANE_WIDTH } from "./GraphCell";
import { type LaneLayout, layoutOf } from "./lanes";
import { CommitGraphView, LIBRARY_BOX, ReactGitLogView } from "./LibraryViews";
import "./proto.css";

/** The dumped histories (scripts/dump-log.mjs writes them to public/data). */
const DATASETS: [string, string][] = [
  ["gen-12k-date", "Generated, 12,000 commits, --date-order"],
  ["gen-12k-topo", "Generated, 12,000 commits, --topo-order"],
  ["gen-12k-default", "Generated, 12,000 commits, plain git log (the app today)"],
  ["gen-12k-all-date", "Generated, all 11 branches, --date-order"],
  ["gen-100k-default", "Generated, 100,000 commits, plain git log"],
  ["git-date", "git/git, 83,187 commits, --date-order"],
  ["git-topo", "git/git, 83,187 commits, --topo-order"],
  ["git-default", "git/git, 83,187 commits, plain git log"],
];

/** The graphs that are a library's whole component, in the panel's place. */
const LIBRARIES = ["commit-graph", "react-git-log-grid", "react-git-log-canvas"];

/** What the page starts with, from the address: `?data=git-topo&cut=40&lanes=8&graph=own&paged=1&limit=2000&width=360`. */
const START = new URLSearchParams(location.search);
const startNumber = (name: string, fallback: number) => (START.has(name) ? Number(START.get(name)) : fallback);

interface ScrollResult {
  rowsPerSecond: number;
  seconds: number;
  frames: number;
  medianMs: number;
  p95Ms: number;
  p99Ms: number;
  maxMs: number;
  /** Frames that took longer than 25 ms: at 60 Hz (16.7 ms a frame), at least one frame missed. */
  missed: number;
  /** From a scroll event to the rows changed in the page (React's work for one step), in ms. */
  updates: number;
  updateMedianMs: number;
  updateP95Ms: number;
  updateMaxMs: number;
  rowsPassed: number;
  commitsLoaded: number;
}

/**
 * Scrolls `list` from the top at a steady speed and records how long each
 * frame took: the measurement of "smooth". The speed is in rows per
 * second, so a 60 Hz and a 120 Hz screen scroll the same distance. A frame
 * time says only whether a frame was missed, so it also times each update:
 * from the scroll event to the moment the rows in the page changed.
 */
function scrollTest(list: HTMLElement, rowsPerSecond: number, seconds: number, loaded: () => number): Promise<ScrollResult> {
  return new Promise((resolve) => {
    list.scrollTop = 0;
    const frames: number[] = [];
    const updates: number[] = [];
    let scrolledAt = 0;
    const onScroll = () => {
      scrolledAt = performance.now();
    };
    const changed = new MutationObserver(() => {
      if (scrolledAt > 0) updates.push(performance.now() - scrolledAt);
      scrolledAt = 0;
    });
    list.addEventListener("scroll", onScroll, { capture: true });
    changed.observe(list, { childList: true, subtree: true });
    let started = 0;
    let last = 0;
    const step = (now: number) => {
      if (started === 0) {
        started = last = now;
      } else {
        frames.push(now - last);
        last = now;
      }
      const elapsed = (now - started) / 1000;
      list.scrollTop = elapsed * rowsPerSecond * COMMIT_ROW_HEIGHT;
      if (elapsed < seconds) {
        requestAnimationFrame(step);
        return;
      }
      list.removeEventListener("scroll", onScroll, { capture: true });
      changed.disconnect();
      const share = (values: number[]) => {
        const sorted = [...values].sort((a, b) => a - b);
        return (part: number) => sorted[Math.min(sorted.length - 1, Math.floor(sorted.length * part))] ?? 0;
      };
      const at = share(frames);
      const update = share(updates);
      const round = (value: number) => Math.round(value * 10) / 10;
      resolve({
        rowsPerSecond,
        seconds,
        frames: frames.length,
        medianMs: round(at(0.5)),
        p95Ms: round(at(0.95)),
        p99Ms: round(at(0.99)),
        maxMs: round(at(1)),
        missed: frames.filter((f) => f > 25).length,
        updates: updates.length,
        updateMedianMs: round(update(0.5)),
        updateP95Ms: round(update(0.95)),
        updateMaxMs: round(update(1)),
        rowsPassed: Math.round(list.scrollTop / COMMIT_ROW_HEIGHT),
        commitsLoaded: loaded(),
      });
    };
    requestAnimationFrame(step);
  });
}

/**
 * The prototype's page: the History list as in the app (the same
 * `VirtualList`, 48 px rows, 200 commits per page) with a graph column
 * before each row, and controls to change the history, the commit order
 * and the layout's limits, and to time the scrolling.
 */
export function Prototype() {
  const [data, setData] = useState(START.get("data") ?? "gen-12k-date");
  const [graph, setGraph] = useState(START.get("graph") ?? "own");
  const [cut, setCut] = useState(startNumber("cut", 0));
  const [maxLanes, setMaxLanes] = useState(startNumber("lanes", 0));
  const [paged, setPaged] = useState(START.get("paged") !== "0");
  const [limit, setLimit] = useState(startNumber("limit", 0));
  const [width, setWidth] = useState(startNumber("width", 360));
  const [all, setAll] = useState<Commit[] | null>(null);
  const [shown, setShown] = useState(HISTORY_PAGE);
  const [selected, setSelected] = useState<string | undefined>();
  const [result, setResult] = useState("");
  /** How long the first draw took, and what the panel then held. */
  const [drawn, setDrawn] = useState<{ ms: number; nodes: number; styleTags: number } | null>(null);
  /** When the thing to draw changed: the first draw is timed from here. */
  const changedAt = useRef(0);

  useEffect(() => {
    let current = true;
    setAll(null);
    setShown(HISTORY_PAGE);
    fetch(`data/${data}.json`)
      .then((response) => response.json())
      .then((commits: Commit[]) => {
        if (!current) return;
        changedAt.current = performance.now();
        setAll(commits);
      });
    return () => {
      current = false;
    };
  }, [data]);

  // The commits "loaded so far": 200 more each time the list nears its end, as
  // in the app; or all at once, up to `limit`.
  const commits = useMemo(
    () => (all ? all.slice(0, paged ? shown : limit > 0 ? limit : all.length) : []),
    [all, paged, shown, limit],
  );

  // The layout goes on from the rows it has when the list only grew.
  const kept = useRef<{ key: string; layout: LaneLayout; ms: number } | null>(null);
  const laid = useMemo(() => {
    const key = `${data}|${cut}|${maxLanes}|${paged}|${limit}|${graph === "own"}`;
    const before = kept.current?.key === key ? kept.current : null;
    const started = performance.now();
    const layout = layoutOf(before?.layout ?? null, graph === "own" ? commits : [], {
      cutAfter: cut > 0 ? cut : undefined,
      maxLanes: maxLanes > 0 ? maxLanes : undefined,
    });
    const took = performance.now() - started;
    kept.current = { key, layout, ms: (before && layout === before.layout ? before.ms : 0) + took };
    return kept.current;
  }, [commits, data, cut, maxLanes, paged, limit, graph]);
  const { layout } = laid;
  const lanes = maxLanes > 0 ? maxLanes : layout.maxWidth;

  const latest = useRef({ count: 0, more: false });
  latest.current = { count: commits.length, more: Boolean(all && paged && commits.length < all.length) };
  const onRangeEnd = useCallback((end: number) => {
    const { count, more } = latest.current;
    if (wantsMore(end, count, more, false)) setShown(count + HISTORY_PAGE);
  }, []);

  const panel = useRef<HTMLDivElement>(null);
  // The first draw: from the change to the second frame after React's update, when it is on screen.
  useEffect(() => {
    if (all === null) return;
    if (changedAt.current === 0) changedAt.current = performance.now();
    const from = changedAt.current;
    changedAt.current = 0;
    setDrawn(null);
    let frame = requestAnimationFrame(() => {
      frame = requestAnimationFrame(() =>
        setDrawn({
          ms: performance.now() - from,
          nodes: panel.current?.querySelectorAll("*").length ?? 0,
          styleTags: document.querySelectorAll("style").length,
        }),
      );
    });
    return () => cancelAnimationFrame(frame);
  }, [all, graph, paged, limit, cut, maxLanes]);
  const library = LIBRARIES.includes(graph);
  const loadMore = useCallback(() => {
    const { count, more } = latest.current;
    if (more) setShown(count + HISTORY_PAGE);
  }, []);
  const run = useCallback(async (rowsPerSecond: number, seconds: number) => {
    const list = panel.current?.querySelector<HTMLElement>(".virtual-list, .proto-library");
    if (!list) return null;
    setResult("Scrolling…");
    const measured = await scrollTest(list, rowsPerSecond, seconds, () => latest.current.count);
    const nodes = panel.current?.querySelectorAll("*").length ?? 0;
    const text = JSON.stringify({ ...measured, panelNodes: nodes }, null, 1);
    setResult(text);
    return { ...measured, panelNodes: nodes };
  }, []);
  // For a script driving the page (the measurements in docs/git-graph.md).
  useEffect(() => {
    (window as unknown as { proto: unknown }).proto = { scrollTest: run, drawn };
  }, [run, drawn]);

  const now = Date.now();
  return (
    <div className="proto">
      <div className="proto-panel" ref={panel} style={{ width }}>
        <div className="history-header">
          <h2 className="history-title">History</h2>
        </div>
        {all === null ? (
          <p className="muted pad">Loading commits…</p>
        ) : library ? (
          <div
            id={LIBRARY_BOX}
            className="proto-library"
            onScroll={(event) => {
              // react-git-log has no "load more": the next 200 come near the end, as in the app.
              const box = event.currentTarget;
              if (box.scrollHeight - box.scrollTop - box.clientHeight < 50 * COMMIT_ROW_HEIGHT) loadMore();
            }}
          >
            {graph === "commit-graph" ? (
              <CommitGraphView commits={commits} more={latest.current.more} onMore={loadMore} />
            ) : (
              <ReactGitLogView commits={commits} canvas={graph === "react-git-log-canvas"} />
            )}
          </div>
        ) : (
          <VirtualList
            key={`${data}|${paged}`}
            label="Commits"
            items={commits}
            rowHeight={COMMIT_ROW_HEIGHT}
            itemKey={commitKey}
            selectedKey={selected}
            onSelect={(c) => setSelected(c.id)}
            more={latest.current.more}
            onRangeEnd={onRangeEnd}
            rowTitle={(c) => `${visibleText(c.summary)}\n${c.shortId} · ${visibleText(c.author)} · ${fullDate(c.date)}`}
            renderRow={(c) => {
              const row = graph === "own" ? layout.rowOf(c.id) : undefined;
              return (
                <>
                  {row && <GraphCell row={row} lanes={lanes} height={COMMIT_ROW_HEIGHT} />}
                  <span className="commit-row">
                    <span className="commit-summary">{visibleText(c.summary)}</span>
                    <span className="commit-meta">
                      <span className="commit-id">{c.shortId}</span> · {visibleText(c.author)} ·{" "}
                      <time dateTime={c.date}>{relativeDate(c.date, now)}</time>
                    </span>
                  </span>
                </>
              );
            }}
          />
        )}
      </div>
      <div className="proto-side">
        <h1>Git graph prototype (T200)</h1>
        <div className="proto-controls">
          <label htmlFor="data">History</label>
          <select id="data" value={data} onChange={(e) => setData(e.target.value)}>
            {DATASETS.map(([key, label]) => (
              <option key={key} value={key}>
                {label}
              </option>
            ))}
          </select>
          <label htmlFor="graph">Graph</label>
          <select id="graph" value={graph} onChange={(e) => setGraph(e.target.value)}>
            <option value="own">Our own lane layout</option>
            <option value="none">No graph (the list as it is today)</option>
            <option value="commit-graph">Library: commit-graph 2.4.0</option>
            <option value="react-git-log-grid">Library: react-git-log 3.5.1, HTML grid</option>
            <option value="react-git-log-canvas">Library: react-git-log 3.5.1, canvas</option>
          </select>
          <label htmlFor="cut">Cut a line after</label>
          <select id="cut" value={cut} onChange={(e) => setCut(Number(e.target.value))}>
            <option value={0}>never</option>
            <option value={100}>100 rows</option>
            <option value={40}>40 rows</option>
            <option value={20}>20 rows</option>
          </select>
          <label htmlFor="lanes">Most lanes</label>
          <select id="lanes" value={maxLanes} onChange={(e) => setMaxLanes(Number(e.target.value))}>
            <option value={0}>no limit</option>
            <option value={12}>12</option>
            <option value={8}>8</option>
            <option value={6}>6</option>
            <option value={4}>4</option>
          </select>
          <label htmlFor="paged">Loading</label>
          <select id="paged" value={paged ? "1" : "0"} onChange={(e) => setPaged(e.target.value === "1")}>
            <option value="1">200 commits at a time, on scroll (as the app)</option>
            <option value="0">all at once</option>
          </select>
          <label htmlFor="limit">All at once: how many</label>
          <select id="limit" value={limit} onChange={(e) => setLimit(Number(e.target.value))}>
            <option value={0}>every commit</option>
            <option value={200}>200</option>
            <option value={2000}>2,000</option>
            <option value={12000}>12,000</option>
          </select>
          <label htmlFor="width">Panel width</label>
          <select id="width" value={width} onChange={(e) => setWidth(Number(e.target.value))}>
            <option value={272}>272 px (the app's default)</option>
            <option value={360}>360 px</option>
            <option value={480}>480 px</option>
          </select>
        </div>
        <ul className="proto-stats">
          <li>
            commits loaded: {commits.length.toLocaleString("en")} of {(all?.length ?? 0).toLocaleString("en")}
          </li>
          <li>layout so far: {laid.ms.toFixed(1)} ms</li>
          <li>
            widest row: {layout.maxWidth} lanes; graph column: {lanes} lanes = {lanes * LANE_WIDTH} px
          </li>
          <li>commits listed after a parent: {layout.parentsAbove}</li>
          <li>
            first draw:{" "}
            {drawn
              ? `${drawn.ms.toFixed(0)} ms; panel: ${drawn.nodes.toLocaleString("en")} elements; <style> tags in the page: ${drawn.styleTags}`
              : "…"}
          </li>
        </ul>
        <div className="proto-buttons">
          <Button onClick={() => void run(60, 10)}>Scroll test: 60 rows/s, 10 s</Button>
          <Button onClick={() => void run(600, 10)}>Scroll test: 600 rows/s, 10 s</Button>
          <Button onClick={() => void run(3000, 10)}>Scroll test: 3,000 rows/s, 10 s</Button>
        </div>
        <pre className="proto-result">{result}</pre>
      </div>
    </div>
  );
}

const commitKey = (c: Commit) => c.id;
