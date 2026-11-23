#!/usr/bin/env node
import assert from "node:assert/strict";
import { mkdir, writeFile } from "node:fs/promises";
import { join, resolve } from "node:path";
import { pathToFileURL } from "node:url";

const UUID = /[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}/i;
const METRICS = ["length", "inputs", "buttons", "tabStops"];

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

/** Pure rendering of budget, { screen, groups: [{ name, contexts }] } and { task, actions | controls, target } attachments. */
export function renderReport(entries) {
  // Check the entire payload, including unused metadata, before writing either format.
  const serialized = JSON.stringify(entries);
  if (UUID.test(serialized)) throw new Error("Experience report must not contain UUIDs");
  const budgets = [];
  const sameNamed = [];
  const tasks = [];
  for (const entry of JSON.parse(serialized)) {
    if ("groups" in entry) {
      sameNamed.push(entry);
    } else if ("task" in entry) {
      entry.verdict = ("actions" in entry ? entry.actions : entry.controls) > entry.target ? "over" : "within";
      tasks.push(entry);
    } else {
      entry.verdict = Object.fromEntries(METRICS.map(metric => [metric,
        entry.measured[metric] === null || entry.measured[metric] > entry.limits[metric] ? "over" : "within",
      ]));
      budgets.push(entry);
    }
  }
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
    json: `${JSON.stringify({ budgets, sameNamed, tasks }, null, 2)}\n`,
    markdown: [
      "# Experience report", "", "Budgets, same-named actions and task action counts are report only.", "",
      "## Contract condition", "", budgetTable(budgets.filter(entry => entry.condition === "contract"), false), "",
      "## Spec measurements", "", budgetTable(budgets.filter(entry => entry.condition === "spec"), true), "",
      "## same-named actions", "", sameNamedRows.join("\n"), "",
      "## Task action counts (scripted minimum path, report only)", "", taskTable(tasks), "",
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
      if (attachment.body && ["budget-", "same-named-", "task-"].some(prefix => attachment.name.startsWith(prefix))) {
        this.entries.push(JSON.parse(attachment.body.toString("utf8")));
      }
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
    // No returned status: budget overruns and task counts over their target never change Playwright's result.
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
    "# Experience report", "", "Budgets, same-named actions and task action counts are report only.", "",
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
  const unreachable = renderReport([{ ...within, measured: { ...within.measured, tabStops: null } }]);
  assert.ok(unreachable.markdown.split("\n").includes("| home | 2700 ✓ | 1 ✓ | 8 ✓ | not reached within 60 ▲ over | topics: 2, attention: 3 |"));
  assert.equal(JSON.parse(unreachable.json).budgets[0].verdict.tabStops, "over");
  assert.equal(unreachable.summary, "[experience-report] 1 screens measured, 1 over the budget (report only); same-named actions: 0 groups");
  const sameNamed = { screen: "topic-evidence", groups: [{ name: "Review this claim", contexts: ["First claim", "none"] }] };
  const mixed = renderReport([within, { ...within, condition: "spec" }, sameNamed, asked]);
  assert.ok(mixed.markdown.split("\n").includes("| home | 2700 ✓ | 1 ✓ | 8 ✓ | 15 ✓ | gate.spec.ts: budget | topics: 2, attention: 3 |"));
  assert.ok(mixed.markdown.split("\n").includes("| topic-evidence | Review this claim ×2 | First claim; none |"));
  assert.ok(mixed.markdown.split("\n").includes("| ask | 3 actions ✓ | ≤ 3 | start: area screen, panel closed, no session, viewport: 1280x900 |"));
  assert.deepEqual(JSON.parse(mixed.json).sameNamed, [sameNamed]);
  assert.deepEqual(JSON.parse(mixed.json).tasks, [{ ...asked, verdict: "within" }]);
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
  ]) assert.throws(() => renderReport([entry]), /must not contain UUIDs/);
  const reporter = new ExperienceReporter();
  reporter.onBegin({ projects: [{ outputDir: "/unused-self-test-output" }] });
  reporter.onTestEnd({}, { attachments: [
    { name: "budget-home", body: Buffer.from(JSON.stringify(within)) },
    { name: "same-named-topic-evidence", body: Buffer.from(JSON.stringify(sameNamed)) },
    { name: "task-ask", body: Buffer.from(JSON.stringify(asked)) },
    { name: "budget-path-only", path: "/must-not-be-read" },
    { name: "unrelated", body: Buffer.from("not JSON") },
  ] });
  assert.deepEqual(reporter.entries, [within, sameNamed, asked]);
  assert.equal(renderReport([]).summary, "[experience-report] 0 screens measured, 0 over the budget (report only); same-named actions: 0 groups");
  console.log("self-test ok");
}

if (process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href && process.argv.includes("--self-test")) {
  selfTest();
}
