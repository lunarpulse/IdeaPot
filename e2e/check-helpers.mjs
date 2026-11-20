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

const matches = (text, pattern) => [...text.matchAll(pattern)];

/** Rules operate on normalized file text; match offsets map back to the original source. */
export const RULES = {
  R1: { text: "data-component selector", match: text => matches(text, /data-component/g) },
  R2: { text: "data-hydrated selector", match: text => matches(text, /data-hydrated/g) },
  R3: { text: "details/summary tag in a locator string", match: text => matches(text, /\blocator[ \t]*\([ \t]*"(?:\\.|[^"\\])*?(?<![\w-])(?:details|summary)(?![\w-])(?:\\.|[^"\\])*"/g) },
  R4: { text: "HTMLDetailsElement", match: text => matches(text, /\bHTMLDetailsElement\b/g) },
  R5: {
    text: "local copy of a shared helper",
    match: text => matches(text, new RegExp(String.raw`^\s*(?:export\s+)?(?:(?:async\s+)?function\s+${RESERVED}\s*[<(]|const\s+${RESERVED}\s*=\s*(?:async\s*)?(?:\([^)]*\)|\w+)\s*(?::[^=]*)?=>)`, "gm")),
  },
  R6: { text: "literal-path goto", match: text => matches(text, /\.goto\s*\(\s*"/g) },
  R7: { text: "inline reflected-cursor readiness wait", match: text => matches(text, /toHaveAttribute\s*\(\s*"data-reflected-cursor"\s*,\s*\/\.\+\/\s*\)/g) },
};

// This is a lexer, not constant propagation: locator(tag) deliberately remains outside its remit.
export function normalizeSource(source) {
  let at = 0;
  const token = (kind, text, start, value) => ({ kind, text, start, value });
  function escaped() {
    at++;
    const char = source[at++] ?? "";
    if (char === "\n") return "";
    if (char === "\r") { if (source[at] === "\n") at++; return ""; }
    const simple = { n: "\n", r: "\r", t: "\t", b: "\b", f: "\f", v: "\v", "0": "\0" };
    if (char in simple) return simple[char];
    if (char === "x" || char === "u") {
      const braced = char === "u" && source[at] === "{";
      if (braced) at++;
      const length = braced ? source.indexOf("}", at) - at : char === "x" ? 2 : 4;
      const digits = source.slice(at, at + length);
      if (length > 0 && /^[\da-f]+$/i.test(digits)) {
        at += length + Number(braced);
        return String.fromCodePoint(Number.parseInt(digits, 16));
      }
    }
    return char;
  }
  function string() {
    const start = at;
    const quote = source[at++];
    let value = "";
    let dynamic = false;
    const expressions = [];
    while (at < source.length) {
      if (source[at] === "\\") { value += escaped(); continue; }
      if (source[at] === quote) { at++; break; }
      if (quote === "`" && source.startsWith("${", at)) {
        dynamic = true;
        value += "${}";
        at += 2;
        expressions.push(...code(true));
        continue;
      }
      value += source[at++];
    }
    const literal = token(dynamic ? "template" : "string", JSON.stringify(value), start, value);
    // Keep interpolated code inspectable, without folding across a dynamic template.
    return expressions.length
      ? [literal, token("space", " ", start), token("code", "(", start), ...expressions, token("code", ")", start)]
      : [literal];
  }
  function code(interpolation = false) {
    const out = [];
    let braces = 0;
    while (at < source.length) {
      const start = at;
      const char = source[at];
      if (char === "}" && interpolation && braces === 0) { at++; break; }
      if (char === "'" || char === '"' || char === "`") { out.push(...string()); continue; }
      if (/\s/.test(char)) {
        while (at < source.length && /\s/.test(source[at])) at++;
        out.push(token("space", source.slice(start, at), start));
        continue;
      }
      if (source.startsWith("//", at) || source.startsWith("/*", at)) {
        if (source[at + 1] === "/") {
          while (at < source.length && source[at] !== "\n") at++;
        } else {
          const end = source.indexOf("*/", at + 2);
          at = end < 0 ? source.length : end + 2;
        }
        out.push(token("space", source.slice(start, at).replace(/[^\r\n]/g, " "), start));
        continue;
      }
      // Regex bodies can contain quotes and comment-like text; do not lex those as JavaScript.
      const previous = out.findLast(part => part.kind !== "space");
      if (char === "/" && (!previous || /^[=(:,\[!?:;{]$/.test(previous.text))) {
        at++;
        let characterClass = false;
        while (at < source.length && !/[\r\n]/.test(source[at])) {
          if (source[at] === "\\") { at += 2; continue; }
          if (source[at] === "[") characterClass = true;
          if (source[at] === "]") characterClass = false;
          if (source[at++] === "/" && !characterClass) break;
        }
        while (at < source.length && /[a-z]/i.test(source[at])) at++;
        out.push(token("regex", source.slice(start, at), start));
        continue;
      }
      if (char === "{") braces++;
      if (char === "}") braces--;
      at++;
      out.push(token("code", char, start));
    }
    return out;
  }
  const tokens = code();
  const folded = [];
  for (let i = 0; i < tokens.length; i++) {
    let current = tokens[i];
    if (current.kind === "string") {
      for (;;) {
        let plus = i + 1;
        while (tokens[plus]?.kind === "space") plus++;
        if (tokens[plus]?.text !== "+") break;
        let next = plus + 1;
        while (tokens[next]?.kind === "space") next++;
        if (tokens[next]?.kind !== "string") break;
        const value = current.value + tokens[next].value;
        current = token("string", JSON.stringify(value), current.start, value);
        i = next;
      }
    }
    folded.push(current);
  }
  let text = "";
  const offsets = [];
  const parentheses = [];
  let braces = 0;
  for (const part of folded) {
    const inArguments = parentheses.length > 0 && parentheses.at(-1) === braces;
    const value = part.kind === "space" && inArguments ? part.text.replace(/[\r\n]/g, " ") : part.text;
    for (let i = 0; i < value.length; i++) offsets.push(part.start + (part.kind === "space" ? i : 0));
    text += value;
    if (part.kind === "code" && part.text === "(") parentheses.push(braces);
    if (part.kind === "code" && part.text === ")") parentheses.pop();
    if (part.kind === "code" && part.text === "{") braces++;
    if (part.kind === "code" && part.text === "}") braces--;
  }
  return { text, offsets };
}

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
        out.push({ offset: at, rule: "R8", text: `import of unknown "${name}"` });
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
    const source = readFileSync(file, "utf8");
    const { text, offsets } = normalizeSource(source);
    const originalLine = offset => source.slice(0, offsets[offset] ?? source.length).split("\n").length;
    const sourceLines = source.split("\n");
    for (const [rule, { match }] of Object.entries(rules)) {
      for (const found of match(text) || []) {
        // Leading whitespace in a declaration must not move its diagnostic to the previous line.
        const offset = found.index + found[0].search(/\S/);
        const line = originalLine(offset);
        out.push({ file, line, rule, text: sourceLines[line - 1].trim().slice(0, 100) });
      }
    }
    for (const found of importViolations(text, exported)) {
      out.push({ file, ...found, line: originalLine(found.offset) });
    }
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
      ["R3", "const multiline = page.locator(\n  'details');"],
      ["R3", "const template = page.locator(`summary`);"],
      ["R1", 'const joined = page.locator("data-" +\n /* join */ "component");'],
      ["R2", 'const joinedHydration = "data-" + "hydrated";'],
      ["R3", 'const joinedTag = page.locator("det" + "ails");'],
      ["R3", "const escapedTag = page.locator('deta\\x69ls');"],
      ["R6", "await page.goto(\n  '/x');"],
      ["R7", "await expect(panel).toHaveAttribute(\n  'data-reflected-cursor', /.+/);"],
      ["R5", "async function\n readyMore(page: Page) {}"],
      ["R1", "const nested = `outer ${`inner ${page.locator('data-' + 'component')}`}`;"],
      ["R1", 'const urlWithSelector = "https://example.test/data-component";'],
    ];
    const header = [`import { cleanHelper, type CleanType } from "./support";`];
    const lines = [...header];
    const expected = [];
    for (const [rule, text] of planted) {
      const line = lines.join("\n").split("\n").length + 1;
      expected.push(`bad.spec.ts:${line} ${rule}`);
      lines.push(text);
    }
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
      `/* page.locator("data-" + "component");`,
      `   page.locator("details"); import { missing } from "./support"; */`,
      `const url = "https://example.test/a//b";`,
      `const marker = "/* not a comment */ // still a string";`,
      `const tag = "details"; page.locator(tag); // Known constant-indirection limitation.`,
      "const nestedClean = `outer ${`inner ${'https://example.test'}`}`;",
      String.raw`const slashPattern = /["'/]+/;`,
      `const inlineClean = 1; // page.locator("data-" + "component")`,
      "const templateComment = `outer ${ /* page.locator('details') */ { nested: `inner ${1}` } }`;",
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
    expected.push("multi.spec.ts:3 R8");
    expected.sort();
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
