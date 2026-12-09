#!/usr/bin/env node
import assert from "node:assert/strict";
import { mkdir, writeFile } from "node:fs/promises";
import { join, resolve } from "node:path";
import { pathToFileURL } from "node:url";

const UUID = /[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}/i;
const METRICS = ["length", "inputs", "buttons", "tabStops"];

const isRecord = value => typeof value === "object" && value !== null && !Array.isArray(value);
const isText = value => typeof value === "string";
const isNumber = value => typeof value === "number" && Number.isFinite(value);

/**
 * The attachments the report collects: the name prefix no other attachment starts with (progress-tracer.spec.ts's own `layout-…` attachments are
 * not the report's), the report section, the key only that kind has, the body's shape as an error names it, and the check of that shape.
 */
const KINDS = [
  {
    prefix: "budget-", section: "budgets", key: "measured",
    shape: "{ screen, condition, origin, measured: { length, inputs, buttons, tabStops }, limits: { length, inputs, buttons, tabStops }, context }",
    fits: entry => isText(entry.screen) && isText(entry.condition) && isText(entry.origin) && isRecord(entry.measured) && isRecord(entry.limits)
      && isRecord(entry.context) && METRICS.every(metric => (entry.measured[metric] === null || isNumber(entry.measured[metric])) && isNumber(entry.limits[metric])),
  },
  {
    prefix: "same-named-", section: "sameNamed", key: "groups",
    shape: "{ screen, groups: [{ name, contexts: [text] }] }",
    fits: entry => isText(entry.screen) && Array.isArray(entry.groups)
      && entry.groups.every(group => isRecord(group) && isText(group.name) && Array.isArray(group.contexts) && group.contexts.every(isText)),
  },
  {
    prefix: "task-", section: "tasks", key: "task",
    shape: "{ task, actions | controls, target, viewport, context }",
    fits: entry => isText(entry.task) && ("actions" in entry ? isNumber(entry.actions) : isNumber(entry.controls)) && isNumber(entry.target)
      && isText(entry.viewport) && isRecord(entry.context),
  },
  {
    prefix: "screen-measure-", section: "layout", key: "measure",
    shape: "{ measure, px, target, viewport, context }",
    fits: entry => isText(entry.measure) && isNumber(entry.px) && isNumber(entry.target) && isText(entry.viewport) && isRecord(entry.context),
  },
  {
    // Items only a person can confirm (real screen-reader speech, the meaning of Korean sentences, the affected people's confirmation): never a
    // verdict. `status` must be the literal "pending", so an entry cannot claim to have passed.
    prefix: "human-pending-", section: "humanPending", key: "pending",
    shape: "{ pending, by, session, status: \"pending\" }",
    fits: entry => isText(entry.pending) && isText(entry.by) && isText(entry.session) && entry.status === "pending",
  },
];

/** The kind whose shape `entry` has whole (told apart by the one kind key it holds), or undefined. */
function kindOf(entry) {
  if (!isRecord(entry)) return undefined;
  const kinds = KINDS.filter(kind => kind.key in entry);
  return kinds.length === 1 && kinds[0].fits(entry) ? kinds[0] : undefined;
}

// Escape content, not the table delimiters or the report's own markup.
function markdown(value) {
  return String(value)
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/\\/g, "&#92;")
    .replace(/\|/g, "&#124;")
    .replace(/`/g, "&#96;")
    .replace(/\*/g, "&#42;")
    .replace(/_/g, "&#95;")
    .replace(/\[/g, "&#91;")
    .replace(/\]/g, "&#93;")
    .replace(/\r\n|\r|\n/g, "<br>");
}

function metricCell(entry, metric) {
  const value = entry.measured[metric];
  const label = value === null ? "not reached within 60" : String(value);
  return `${label} ${entry.verdict[metric] === "over" ? "▲ over" : "✓"}`;
}

function contextCell(context) {
  return Object.entries(context).map(([key, value]) => `${key}: ${value}`).join(", ") || "none";
}

function budgetTable(entries, withOrigin) {
  const rows = [
    `| screen | length | inputs | actions | tab stops |${withOrigin ? " origin |" : ""} context |`,
    `| --- | --- | --- | --- | --- |${withOrigin ? " --- |" : ""} --- |`,
  ];
  for (const entry of entries) {
    rows.push(`| ${markdown(entry.screen)} | ${METRICS.map(metric => metricCell(entry, metric)).join(" | ")} |${withOrigin ? ` ${markdown(entry.origin)} |` : ""} ${markdown(contextCell(entry.context))} |`);
  }
  return rows.join("\n");
}

function taskTable(entries) {
  const rows = ["| task | measured | target | context |", "| --- | --- | --- | --- |"];
  for (const entry of entries) {
    const measured = "actions" in entry ? `${entry.actions} actions` : `${entry.controls} controls`;
    rows.push(`| ${markdown(entry.task)} | ${measured} ${entry.verdict === "over" ? "▲ over" : "✓"} | ≤ ${entry.target} | ${markdown(contextCell({ ...entry.context, viewport: entry.viewport }))} |`);
  }
  return rows.join("\n");
}

function layoutTable(entries) {
  const rows = ["| measure | px | target | viewport | context |", "| --- | --- | --- | --- | --- |"];
  for (const entry of entries) {
    rows.push(`| ${markdown(entry.measure)} | ${entry.px} ${entry.verdict === "over" ? "▲ over" : "✓"} | ≤ ${entry.target} | ${markdown(entry.viewport)} | ${markdown(contextCell(entry.context))} |`);
  }
  return rows.join("\n");
}

function humanPendingTable(entries) {
  const rows = ["| pending confirmation | confirmed by | session | status |", "| --- | --- | --- | --- |"];
  for (const entry of entries) {
    rows.push(`| ${markdown(entry.pending)} | ${markdown(entry.by)} | ${markdown(entry.session)} | pending (not passed) |`);
  }
  return rows.join("\n");
}

/** Pure rendering of the `KINDS` bodies; an entry with none of their shapes is an error naming the shapes, never a row with holes. */
export function renderReport(entries) {
  // Check the entire payload, including unused metadata, before writing either format.
  const serialized = JSON.stringify(entries);
  if (UUID.test(serialized)) throw new Error("Experience report must not contain UUIDs");
  const sections = { budgets: [], sameNamed: [], tasks: [], layout: [], humanPending: [] };
  for (const entry of JSON.parse(serialized)) {
    const kind = kindOf(entry);
    if (!kind) {
      const keys = isRecord(entry) ? `the keys ${Object.keys(entry).join(", ") || "(none)"}` : `the value ${JSON.stringify(entry)}`;
      throw new Error(`Experience report: an entry with ${keys} has none of the report's shapes: ${KINDS.map(known => `${known.prefix}… ${known.shape}`).join("; ")}`);
    }
    if (kind.section === "layout") {
      entry.verdict = entry.px > entry.target ? "over" : "within";
    } else if (kind.section === "tasks") {
      entry.verdict = ("actions" in entry ? entry.actions : entry.controls) > entry.target ? "over" : "within";
    } else if (kind.section === "budgets") {
      entry.verdict = Object.fromEntries(METRICS.map(metric => [metric,
        entry.measured[metric] === null || entry.measured[metric] > entry.limits[metric] ? "over" : "within",
      ]));
    }
    sections[kind.section].push(entry);
  }
  const { budgets, sameNamed, tasks, layout, humanPending } = sections;
  const overBudget = budgets.filter(entry => METRICS.some(metric => entry.verdict[metric] === "over")).length;
  const sameNamedGroups = sameNamed.reduce((count, entry) => count + entry.groups.length, 0);
  const summary = `[experience-report] ${budgets.length} screens measured, ${overBudget} over the budget (report only); same-named actions: ${sameNamedGroups} groups`;
  const sameNamedRows = ["| screen | action | contexts |", "| --- | --- | --- |"];
  for (const entry of sameNamed) {
    for (const group of entry.groups) {
      sameNamedRows.push(`| ${markdown(entry.screen)} | ${markdown(group.name)} ×${group.contexts.length} | ${group.contexts.map(markdown).join("; ")} |`);
    }
  }
  return {
    json: `${JSON.stringify({ budgets, sameNamed, tasks, layout, humanPending }, null, 2)}\n`,
    markdown: [
      "# Experience report", "", "Budgets, same-named actions, task action counts and layout measurements are report only.", "",
      "## Contract condition", "", budgetTable(budgets.filter(entry => entry.condition === "contract"), false), "",
      "## Spec measurements", "", budgetTable(budgets.filter(entry => entry.condition === "spec"), true), "",
      "## same-named actions", "", sameNamedRows.join("\n"), "",
      "## Task action counts (scripted minimum path, report only)", "", taskTable(tasks), "",
      "## Layout measurements (report only)", "", layoutTable(layout), "",
      "## Human confirmation pending (not passed)", "", "Nothing here was checked by the automated run: a person has to confirm each item, and none of them counts as passed.", "", humanPendingTable(humanPending), "",
    ].join("\n"),
    summary,
  };
}

export default class ExperienceReporter {
  entries = [];

  onBegin(config) {
    this.outputDir = config.projects[0].outputDir;
  }

  onTestEnd(_test, result) {
    for (const attachment of result.attachments) {
      const kind = attachment.body && KINDS.find(known => attachment.name.startsWith(known.prefix));
      if (!kind) continue;
      let entry;
      try {
        entry = JSON.parse(attachment.body.toString("utf8"));
      } catch {
        entry = undefined;
      }
      // A report prefix with another body is a broken attachment: fail loud with its name and the shape it must have (a reporter error fails the run).
      if (kindOf(entry) !== kind) throw new Error(`Experience report: attachment "${attachment.name}" is not a ${kind.prefix}… entry; expected ${kind.shape}`);
      this.entries.push(entry);
    }
  }

  async onEnd() {
    const report = renderReport(this.entries);
    await mkdir(this.outputDir, { recursive: true });
    await Promise.all([
      writeFile(join(this.outputDir, "experience-report.json"), report.json),
      writeFile(join(this.outputDir, "experience-report.md"), report.markdown),
    ]);
    console.log(report.summary);
    // No returned status: budget overruns, task counts and layout measurements over their target never change Playwright's result.
  }
}

function selfTest() {
  const within = {
    screen: "home", condition: "contract", origin: "gate.spec.ts: budget", viewport: "1440x900",
    measured: { length: 2700, inputs: 1, buttons: 8, tabStops: 15 },
    limits: { length: 2700, inputs: 1, buttons: 8, tabStops: 15 },
    verdict: { length: "within", inputs: "within", buttons: "within", tabStops: "within" },
    context: { topics: 2, attention: 3 },
  };
  const original = JSON.stringify(within);
  const report = renderReport([within, within]);
  const withinRow = "| home | 2700 ✓ | 1 ✓ | 8 ✓ | 15 ✓ | topics: 2, attention: 3 |";
  assert.equal(report.markdown.split("\n").filter(line => line === withinRow).length, 2, "repeated screen measurements remain separate rows");
  assert.equal(report.summary, "[experience-report] 2 screens measured, 0 over the budget (report only); same-named actions: 0 groups");
  assert.equal(JSON.parse(report.json).budgets.length, 2);
  assert.equal(JSON.stringify(within), original, "rendering does not mutate input");
  const expectedRows = {
    length: "| home | 2701 ▲ over | 1 ✓ | 8 ✓ | 15 ✓ | topics: 2, attention: 3 |",
    inputs: "| home | 2700 ✓ | 2 ▲ over | 8 ✓ | 15 ✓ | topics: 2, attention: 3 |",
    buttons: "| home | 2700 ✓ | 1 ✓ | 9 ▲ over | 15 ✓ | topics: 2, attention: 3 |",
    tabStops: "| home | 2700 ✓ | 1 ✓ | 8 ✓ | 16 ▲ over | topics: 2, attention: 3 |",
  };
  for (const metric of METRICS) {
    const entry = { ...within, measured: { ...within.measured, [metric]: within.limits[metric] + 1 } };
    const over = renderReport([entry]);
    assert.ok(over.markdown.split("\n").includes(expectedRows[metric]), `${metric} over-budget row`);
    assert.deepEqual(JSON.parse(over.json).budgets[0].verdict, { ...within.verdict, [metric]: "over" });
    assert.equal(over.summary, "[experience-report] 1 screens measured, 1 over the budget (report only); same-named actions: 0 groups");
  }
  assert.equal(report.markdown, [
    "# Experience report", "", "Budgets, same-named actions, task action counts and layout measurements are report only.", "",
    "## Contract condition", "",
    "| screen | length | inputs | actions | tab stops | context |",
    "| --- | --- | --- | --- | --- | --- |",
    withinRow, withinRow, "", "## Spec measurements", "",
    "| screen | length | inputs | actions | tab stops | origin | context |",
    "| --- | --- | --- | --- | --- | --- | --- |",
    "", "## same-named actions", "",
    "| screen | action | contexts |", "| --- | --- | --- |", "",
    "## Task action counts (scripted minimum path, report only)", "",
    "| task | measured | target | context |", "| --- | --- | --- | --- |", "",
    "## Layout measurements (report only)", "",
    "| measure | px | target | viewport | context |", "| --- | --- | --- | --- | --- |", "",
    "## Human confirmation pending (not passed)", "",
    "Nothing here was checked by the automated run: a person has to confirm each item, and none of them counts as passed.", "",
    "| pending confirmation | confirmed by | session | status |", "| --- | --- | --- | --- |", "",
  ].join("\n"));
  // Task counts: an action count and a control count within their target and over it, each its own row; the JSON keeps the verdict.
  const asked = { task: "ask", actions: 3, target: 3, context: { start: "area screen, panel closed, no session" }, viewport: "1280x900", origin: "panel.spec.ts: ask" };
  const controls = { task: "controls-new", controls: 5, target: 6, context: { session: "none" }, viewport: "1280x900", origin: "panel.spec.ts: ask" };
  const tasks = renderReport([asked, controls, { ...asked, actions: 4 }, { ...controls, controls: 7 }]);
  const taskLines = tasks.markdown.split("\n");
  for (const row of [
    "| ask | 3 actions ✓ | ≤ 3 | start: area screen, panel closed, no session, viewport: 1280x900 |",
    "| controls-new | 5 controls ✓ | ≤ 6 | session: none, viewport: 1280x900 |",
    "| ask | 4 actions ▲ over | ≤ 3 | start: area screen, panel closed, no session, viewport: 1280x900 |",
    "| controls-new | 7 controls ▲ over | ≤ 6 | session: none, viewport: 1280x900 |",
  ]) assert.ok(taskLines.includes(row), `task row ${row}`);
  assert.deepEqual(JSON.parse(tasks.json).tasks.map(entry => entry.verdict), ["within", "within", "over", "over"]);
  assert.equal(JSON.parse(tasks.json).budgets.length, 0, "a task count is never a screen budget");
  assert.equal(tasks.summary, "[experience-report] 0 screens measured, 0 over the budget (report only); same-named actions: 0 groups");
  assert.ok(taskLines.indexOf("## Task action counts (scripted minimum path, report only)") > taskLines.indexOf("## same-named actions"));
  // Layout measurements: a height and a position within their target and over it, each its own row in the last section; the JSON keeps the verdict;
  // a layout measurement is neither a screen budget nor a task count.
  const header = { measure: "header-height", px: 196.85, target: 200, viewport: "1280x900", context: { panel: "closed", language: "en" }, origin: "layout.spec.ts: header" };
  const opener = { measure: "statement-opener-bottom", px: 791.6, target: 900, viewport: "1280x900", context: { change: "none" }, origin: "layout.spec.ts: decision" };
  const layout = renderReport([header, opener, { ...header, px: 224.81 }, { ...opener, px: 1027.3 }]);
  const layoutLines = layout.markdown.split("\n");
  for (const row of [
    "| header-height | 196.85 ✓ | ≤ 200 | 1280x900 | panel: closed, language: en |",
    "| statement-opener-bottom | 791.6 ✓ | ≤ 900 | 1280x900 | change: none |",
    "| header-height | 224.81 ▲ over | ≤ 200 | 1280x900 | panel: closed, language: en |",
    "| statement-opener-bottom | 1027.3 ▲ over | ≤ 900 | 1280x900 | change: none |",
  ]) assert.ok(layoutLines.includes(row), `layout row ${row}`);
  assert.deepEqual(JSON.parse(layout.json).layout.map(entry => entry.verdict), ["within", "within", "over", "over"]);
  assert.equal(JSON.parse(layout.json).budgets.length, 0, "a layout measurement is never a screen budget");
  assert.equal(JSON.parse(layout.json).tasks.length, 0, "a layout measurement is never a task count");
  assert.equal(layout.summary, "[experience-report] 0 screens measured, 0 over the budget (report only); same-named actions: 0 groups");
  assert.equal(layoutLines.indexOf("## Layout measurements (report only)"), layoutLines.lastIndexOf("## Layout measurements (report only)"));
  assert.ok(layoutLines.indexOf("## Layout measurements (report only)") > layoutLines.indexOf("## Task action counts (scripted minimum path, report only)"));
  assert.equal(renderReport([{ ...header, px: 200 }]).markdown.split("\n").includes("| header-height | 200 ✓ | ≤ 200 | 1280x900 | panel: closed, language: en |"), true, "the target itself is within");
  assert.ok(renderReport([{ ...header, measure: "a|b" }]).markdown.includes("| a&#124;b | 196.85 ✓ |"), "a measure name is escaped");
  const unreachable = renderReport([{ ...within, measured: { ...within.measured, tabStops: null } }]);
  assert.ok(unreachable.markdown.split("\n").includes("| home | 2700 ✓ | 1 ✓ | 8 ✓ | not reached within 60 ▲ over | topics: 2, attention: 3 |"));
  assert.equal(JSON.parse(unreachable.json).budgets[0].verdict.tabStops, "over");
  assert.equal(unreachable.summary, "[experience-report] 1 screens measured, 1 over the budget (report only); same-named actions: 0 groups");
  const sameNamed = { screen: "topic-evidence", groups: [{ name: "Review this claim", contexts: ["First claim", "none"] }] };
  const mixed = renderReport([within, { ...within, condition: "spec" }, sameNamed, asked, header]);
  assert.ok(mixed.markdown.split("\n").includes("| home | 2700 ✓ | 1 ✓ | 8 ✓ | 15 ✓ | gate.spec.ts: budget | topics: 2, attention: 3 |"));
  assert.ok(mixed.markdown.split("\n").includes("| topic-evidence | Review this claim ×2 | First claim; none |"));
  assert.ok(mixed.markdown.split("\n").includes("| ask | 3 actions ✓ | ≤ 3 | start: area screen, panel closed, no session, viewport: 1280x900 |"));
  assert.ok(mixed.markdown.split("\n").includes("| header-height | 196.85 ✓ | ≤ 200 | 1280x900 | panel: closed, language: en |"));
  assert.deepEqual(JSON.parse(mixed.json).sameNamed, [sameNamed]);
  assert.deepEqual(JSON.parse(mixed.json).tasks, [{ ...asked, verdict: "within" }]);
  assert.deepEqual(JSON.parse(mixed.json).layout, [{ ...header, verdict: "within" }]);
  assert.equal(mixed.summary, "[experience-report] 2 screens measured, 0 over the budget (report only); same-named actions: 1 groups");
  const escaped = renderReport([
    { ...within, condition: "spec", origin: "a|b\nc`d*[e]_\\<f>&" },
    { screen: "topic-evidence", groups: [{ name: "A|B", contexts: ["<tag>\nnext", "none"] }] },
  ]);
  assert.ok(escaped.markdown.includes("a&#124;b<br>c&#96;d&#42;&#91;e&#93;&#95;&#92;&lt;f&gt;&amp;"));
  assert.ok(escaped.markdown.split("\n").includes("| topic-evidence | A&#124;B ×2 | &lt;tag&gt;<br>next; none |"));
  const planted = "01234567-89AB-CDEF-0123-456789abcdef";
  for (const entry of [
    { ...within, origin: planted },
    { ...within, screen: planted },
    { ...within, extra: { id: planted } },
    { screen: "topic-evidence", groups: [{ name: planted, contexts: ["none", "none"] }] },
    { screen: "topic-evidence", groups: [{ name: "Review this claim", contexts: [planted, "none"] }] },
    { ...asked, context: { topic: planted } },
    { ...controls, origin: planted },
    { ...header, context: { topic: planted } },
    { ...opener, origin: planted },
    { ...header, measure: planted },
  ]) assert.throws(() => renderReport([entry]), /must not contain UUIDs/);
  const reporter = new ExperienceReporter();
  reporter.onBegin({ projects: [{ outputDir: "/unused-self-test-output" }] });
  reporter.onTestEnd({}, { attachments: [
    { name: "budget-home", body: Buffer.from(JSON.stringify(within)) },
    { name: "same-named-topic-evidence", body: Buffer.from(JSON.stringify(sameNamed)) },
    { name: "task-ask", body: Buffer.from(JSON.stringify(asked)) },
    { name: "screen-measure-header-height", body: Buffer.from(JSON.stringify(header)) },
    { name: "screen-measure-path-only", path: "/must-not-be-read" },
    { name: "budget-path-only", path: "/must-not-be-read" },
    { name: "unrelated", body: Buffer.from("not JSON") },
  ] });
  assert.deepEqual(reporter.entries, [within, sameNamed, asked, header]);
  // No report prefix starts another one, so an attachment belongs to one kind at most.
  for (const kind of KINDS) for (const other of KINDS) if (other !== kind) assert.ok(!other.prefix.startsWith(kind.prefix), `${other.prefix} starts with ${kind.prefix}`);
  // progress-tracer.spec.ts's own attachments under their real names, `layout-{window}` ({ window, before, during }) and `layout-{window}-after`
  // (one progressLayout reading), and the prefix 12.25 first used are no report attachment: no section picks them up.
  const reading = {
    viewport: { width: 1280, height: 900 }, panel: { x: 896, y: 186.42, width: 360, height: 689.58 }, button: { x: 921, y: 576.64, width: 110.63, height: 45.59 },
    status: "", elapsed: null, buttonLabel: "Ask privately", lines: 0, rowWrap: "nowrap",
  };
  const tracerLayout = { window: "1280x900", before: reading, during: { "Gathering the topic context": { ...reading, status: "Gathering the topic context" } } };
  const tracer = new ExperienceReporter();
  tracer.onTestEnd({}, { attachments: [
    { name: "layout-1280x900", body: Buffer.from(JSON.stringify(tracerLayout)) },
    { name: "layout-1280x900-after", body: Buffer.from(JSON.stringify(reading)) },
    { name: "layout-ko-320x568-wide", body: Buffer.from(JSON.stringify({ ...tracerLayout, window: "ko-320x568-wide" })) },
    { name: "layout-header-height", body: Buffer.from(JSON.stringify(header)) },
  ] });
  assert.deepEqual(tracer.entries, []);
  // Rendered directly, such a body is an error that names the report's shapes, not a TypeError or a row with holes.
  for (const entry of [tracerLayout, reading, { window: "1280x900", before: {}, during: {} }, null, { ...header, task: "ask" }]) {
    assert.throws(() => renderReport([entry]), error => !(error instanceof TypeError) && error.message.startsWith("Experience report: an entry with ")
      && error.message.includes("screen-measure-… { measure, px, target, viewport, context }"));
  }
  // A report prefix with another body fails loud, naming the attachment and the shape it must have.
  const budgetShape = "{ screen, condition, origin, measured: { length, inputs, buttons, tabStops }, limits: { length, inputs, buttons, tabStops }, context }";
  for (const [prefix, name, body, shape] of [
    ["screen-measure-", "screen-measure-1280x900", JSON.stringify(tracerLayout), "{ measure, px, target, viewport, context }"],
    ["screen-measure-", "screen-measure-header-height", JSON.stringify({ ...header, px: "196.85" }), "{ measure, px, target, viewport, context }"],
    ["screen-measure-", "screen-measure-header-height", "not JSON", "{ measure, px, target, viewport, context }"],
    ["budget-", "budget-home", JSON.stringify(reading), budgetShape],
    ["budget-", "budget-home", JSON.stringify({ ...within, measured: { length: 2700 } }), budgetShape],
    ["same-named-", "same-named-topic-evidence", JSON.stringify({ screen: "topic-evidence", groups: [{ name: "Review this claim" }] }), "{ screen, groups: [{ name, contexts: [text] }] }"],
    ["task-", "task-ask", JSON.stringify({ ...asked, actions: undefined }), "{ task, actions | controls, target, viewport, context }"],
    ["task-", "task-ask", JSON.stringify(header), "{ task, actions | controls, target, viewport, context }"],
  ]) {
    const broken = new ExperienceReporter();
    assert.throws(() => broken.onTestEnd({}, { attachments: [{ name, body: Buffer.from(body) }] }), {
      message: `Experience report: attachment "${name}" is not a ${prefix}… entry; expected ${shape}`,
    });
    assert.deepEqual(broken.entries, []);
  }
  // Human confirmation pending: its own section, never a verdict; an entry that claims another status is a broken attachment.
  const pending = { pending: "Real screen-reader speech of the live regions and the focus order", by: "screen-reader users", session: "14.10", status: "pending" };
  const koreanMeaning = { pending: "The meaning of the Korean sentences", by: "Korean readers", session: "13.9|14.10", status: "pending" };
  const waived = renderReport([pending, koreanMeaning, within]);
  const waivedLines = waived.markdown.split("\n");
  assert.ok(waivedLines.includes("## Human confirmation pending (not passed)"));
  assert.ok(waivedLines.includes("| Real screen-reader speech of the live regions and the focus order | screen-reader users | 14.10 | pending (not passed) |"));
  assert.ok(waivedLines.includes("| The meaning of the Korean sentences | Korean readers | 13.9&#124;14.10 | pending (not passed) |"));
  assert.ok(waivedLines.indexOf("## Human confirmation pending (not passed)") > waivedLines.indexOf("## Layout measurements (report only)"));
  assert.equal(waivedLines.filter(line => /\bpassed\b/.test(line) && !/not passed|never counts|none of them counts/.test(line)).length, 0, "no line reports a human item as passed");
  assert.deepEqual(JSON.parse(waived.json).humanPending, [pending, koreanMeaning]);
  assert.equal(JSON.parse(waived.json).budgets.length, 1, "a pending item is never a screen budget");
  assert.equal(waived.summary, "[experience-report] 1 screens measured, 0 over the budget (report only); same-named actions: 0 groups");
  const pendingReporter = new ExperienceReporter();
  pendingReporter.onTestEnd({}, { attachments: [{ name: "human-pending-speech", body: Buffer.from(JSON.stringify(pending)) }] });
  assert.deepEqual(pendingReporter.entries, [pending]);
  for (const broken of [{ ...pending, status: "passed" }, { ...pending, status: undefined }, { pending: "x", by: "y", status: "pending" }]) {
    const rejected = new ExperienceReporter();
    assert.throws(() => rejected.onTestEnd({}, { attachments: [{ name: "human-pending-speech", body: Buffer.from(JSON.stringify(broken)) }] }), {
      message: "Experience report: attachment \"human-pending-speech\" is not a human-pending-… entry; expected { pending, by, session, status: \"pending\" }",
    });
    assert.throws(() => renderReport([broken]), /has none of the report's shapes/);
  }
  assert.equal(renderReport([]).summary, "[experience-report] 0 screens measured, 0 over the budget (report only); same-named actions: 0 groups");
  console.log("self-test ok");
}

if (process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href && process.argv.includes("--self-test")) {
  selfTest();
}
