#!/usr/bin/env node
// Static check: spec files reach screen structure only through the helpers in `support.ts`.
//   node check-helpers.mjs                 every `*.spec.ts` next to this script
//   node check-helpers.mjs a.spec.ts ...   only those files (batch progress)
//   node check-helpers.mjs --self-test     plants one violation per rule and proves each rule fires
// Helper modules (`support.ts`, `sharing-policy.ts`) are never scanned: they are where structure selectors live.
import { existsSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { basename, dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const RESERVED = String.raw`(?:ready\w*|form|commit|submit|signIn|openSession|openTopic|openEvidence|openUnderstanding|openDecision|goToArea|openHome|reloadWorkbench)`;

/** Line rules (a matcher returns whether, or how many times, the line violates); R8 (imports must exist in support.ts) is checked separately because it spans lines. */
export const RULES = {
  R1: { text: "data-component selector", match: line => /data-component/.test(line) },
  R2: { text: "data-hydrated selector", match: line => /data-hydrated/.test(line) },
  R3: { text: "details/summary tag in a locator string", match: line => (line.match(/locator\(\s*(["'`])(?:(?!\1).)*?(?<![\w-])(?:details|summary)(?![\w-])/g) ?? []).length },
  R4: { text: "HTMLDetailsElement", match: line => /HTMLDetailsElement/.test(line) },
  R5: {
    text: "local copy of a shared helper",
    match: line => new RegExp(String.raw`^\s*(?:export\s+)?(?:(?:async\s+)?function\s+${RESERVED}\s*[<(]|const\s+${RESERVED}\s*=\s*(?:async\s*)?(?:\([^)]*\)|\w+)\s*(?::[^=]*)?=>)`).test(line),
  },
  R6: { text: "literal-path goto", match: line => /\.goto\(\s*["'`]/.test(line) },
  R7: { text: "inline reflected-cursor readiness wait", match: line => /toHaveAttribute\(\s*"data-reflected-cursor"\s*,\s*\/\.\+\/\s*\)/.test(line) },
};

export function supportExports(supportPath) {
  const text = readFileSync(supportPath, "utf8");
  const names = new Set();
  for (const match of text.matchAll(/^export\s+(?:async\s+function|function|const|let|type|interface|class)\s+(\w+)/gm)) names.add(match[1]);
  return names;
}

function importViolations(text, exported) {
  const out = [];
  for (const match of text.matchAll(/import\s+(?:type\s+)?\{([^}]*)\}\s+from\s+["']\.\/support(?:\.ts)?["']/g)) {
    const bodyStart = match.index + match[0].indexOf("{") + 1;
    let offset = 0;
    for (const part of match[1].split(",")) {
      const name = part.replace(/\/\/.*$/gm, "").trim().replace(/^type\s+/, "").split(/\s+as\s+/)[0].trim();
      if (name && !exported.has(name)) {
        const at = bodyStart + offset + part.indexOf(name);
        out.push({ line: text.slice(0, at).split("\n").length, rule: "R8", text: `import of unknown "${name}"` });
      }
      offset += part.length + 1;
    }
  }
  return out;
}

/** Returns `[{ file, line, rule, text }]` for the given spec files. `rules` can be overridden (self-test). */
export function checkFiles(files, supportPath, rules = RULES) {
  const exported = supportExports(supportPath);
  const out = [];
  for (const file of files) {
    const text = readFileSync(file, "utf8");
    text.split("\n").forEach((line, index) => {
      if (line.trimStart().startsWith("//")) return;
      for (const [rule, { match }] of Object.entries(rules)) for (let n = Number(match(line)); n > 0; n--) out.push({ file, line: index + 1, rule, text: line.trim().slice(0, 100) });
    });
    const uncommented = text.split("\n").map(line => (line.trimStart().startsWith("//") ? "" : line)).join("\n");
    for (const found of importViolations(uncommented, exported)) out.push({ file, ...found });
  }
  return out.sort((a, b) => a.file.localeCompare(b.file) || a.line - b.line || a.rule.localeCompare(b.rule));
}

export function specFiles(directory) {
  return readdirSync(directory).filter(name => name.endsWith(".spec.ts")).sort().map(name => join(directory, name));
}

function selfTest() {
  const directory = mkdtempSync(join(tmpdir(), "check-helpers-"));
  const failures = [];
  try {
    const planted = [
      ["R1", `const root = page.locator('[data-component="x"]');`],
      ["R2", `await expect(page.locator("main")).toHaveAttribute("data-hydrated", "true");`],
      ["R3", `const d = page.locator("details");`],
      ["R3", `const s = page.locator("section > summary");`],
      ["R4", `const open = await d.evaluate(e => (e as HTMLDetailsElement).open);`],
      ["R5", `async function ready(page: Page) {}`],
      ["R5", `const commit = async (page: Page, name: string): Promise<void> => {};`],
      ["R5", `export function signIn(page: Page) {}`],
      ["R5", `async function goToArea(page: Page, area: string) {}`],
      ["R5", `const openDecision = async (page: Page, topic: string) => {};`],
      ["R5", `export async function openEvidence(page: Page, topic: string) {}`],
      ["R5", `function openUnderstanding<T>(page: Page) {}`],
      ["R6", `await page.goto("/x");`],
      ["R6", "await page.goto(`/topic/${id}`);"],
      ["R7", `await expect(panel).toHaveAttribute("data-reflected-cursor", /.+/);`],
      ["R8", `import { notExported } from "./support";`],
    ];
    const header = [`import { cleanHelper, type CleanType } from "./support";`];
    const lines = [...header, ...planted.map(([, text]) => text)];
    writeFileSync(join(directory, "bad.spec.ts"), lines.join("\n") + "\n");
    // The same content as a helper module and comment-only/clean specs must not be reported.
    writeFileSync(join(directory, "helper.ts"), lines.join("\n") + "\n");
    writeFileSync(join(directory, "clean.spec.ts"), [
      `import {`,
      `  cleanHelper,`,
      `  type CleanType,`,
      `  other as renamed,`,
      `} from "./support";`,
      `// closed <details> [data-component="x"] data-hydrated page.goto("/x") HTMLDetailsElement`,
      `  // async function ready(page: Page) {}`,
      `const readyNow = await cleanHelper(page);`,
      `await page.getByRole("button", { name: "details", exact: true }).click();`,
      `const locator = page.locator("#summary-box");`,
      `await openTopic(page, topic);`,
      `await openEvidence(page, topic);`,
      `await goToArea(page, "decision");`,
      `const openedDecision = await openDecision(page, topic);`,
    ].join("\n") + "\n");
    writeFileSync(join(directory, "support.ts"), [
      `export async function cleanHelper() {}`,
      `export type CleanType = string;`,
      `export const other = 1;`,
    ].join("\n") + "\n");
    // A multi-line import must be reported at the offending name's own line.
    writeFileSync(join(directory, "multi.spec.ts"), [`import {`, `  cleanHelper,`, `  missing,`, `} from "./support";`].join("\n") + "\n");
    // R8 must ignore a commented-out import, like every other rule does.
    writeFileSync(join(directory, "commented.spec.ts"), [`// import { notExported } from "./support";`, `const x = 1;`].join("\n") + "\n");

    const supportPath = join(directory, "support.ts");
    const files = specFiles(directory);
    if (files.some(file => basename(file) === "helper.ts" || basename(file) === "support.ts")) failures.push("helper modules are scanned");
    const expected = planted.map(([rule], index) => `bad.spec.ts:${index + 2} ${rule}`).concat(["multi.spec.ts:3 R8"]).sort();
    const describe = found => found.map(v => `${basename(v.file)}:${v.line} ${v.rule}`).sort();
    const actual = describe(checkFiles(files, supportPath));
    if (JSON.stringify(actual) !== JSON.stringify(expected)) failures.push(`reported ${JSON.stringify(actual)} but expected ${JSON.stringify(expected)}`);
    const rules = new Set(actual.map(entry => entry.split(" ")[1]));
    for (const rule of [...Object.keys(RULES), "R8"]) if (!rules.has(rule)) failures.push(`${rule} never fired`);
    // Non-vacuity: blanking any one rule must change the result.
    for (const rule of Object.keys(RULES)) {
      const blanked = { ...RULES, [rule]: { ...RULES[rule], match: () => false } };
      const without = describe(checkFiles(files, supportPath, blanked));
      if (JSON.stringify(without) === JSON.stringify(actual)) failures.push(`${rule} can be blanked without the self-test noticing`);
      if (without.some(entry => entry.endsWith(` ${rule}`))) failures.push(`${rule} still reported after blanking`);
    }
    // R8 non-vacuity: a support.ts that exports the missing names makes the R8 reports go away.
    writeFileSync(supportPath, [`export const cleanHelper = 1;`, `export type CleanType = string;`, `export const other = 1;`, `export const notExported = 1;`, `export const missing = 1;`].join("\n") + "\n");
    if (describe(checkFiles(files, supportPath)).some(entry => entry.endsWith(" R8"))) failures.push("R8 reported although every import is exported");
  } finally {
    rmSync(directory, { recursive: true, force: true });
  }
  if (failures.length) {
    for (const failure of failures) console.error(`self-test FAILED: ${failure}`);
    return 1;
  }
  console.log(`self-test ok: R1-R${Object.keys(RULES).length + 1} each fire on their planted line; helper modules and comments are ignored; blanking any rule is detected`);
  return 0;
}

function main(args) {
  if (args.includes("--self-test")) return selfTest();
  const supportPath = join(here, "support.ts");
  const files = args.length ? args.map(arg => resolve(arg)) : specFiles(here);
  for (const file of files) if (!existsSync(file)) { console.error(`no such file: ${file}`); return 2; }
  for (const file of files) if (!file.endsWith(".spec.ts")) { console.error(`not a spec file: ${file}`); return 2; }
  const violations = checkFiles(files, supportPath);
  for (const v of violations) console.log(`${v.file.startsWith(here) ? join("e2e", basename(v.file)) : v.file}:${v.line} ${v.rule} ${v.text}`);
  console.log(`${violations.length} violations in ${files.length} spec files`);
  return violations.length ? 1 : 0;
}

if (resolve(process.argv[1] ?? "") === fileURLToPath(import.meta.url)) process.exit(main(process.argv.slice(2)));
