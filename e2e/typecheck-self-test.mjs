#!/usr/bin/env node
// Self-test for `npm run typecheck`: plants a spec that uses a name it never imports or declares and proves the real
// project check (the same command Compose runs) rejects that file with TS2304, so a missing import in a spec fails
// before the browser run instead of as a runtime ReferenceError inside it.
import { spawnSync } from "node:child_process";
import { randomUUID } from "node:crypto";
import { rmSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const name = `typecheck-plant-${randomUUID().slice(0, 8)}.spec.ts`;
const planted = join(here, name);
try {
  writeFileSync(planted, "export const planted = neverImportedName(\"planted\");\n");
  const result = spawnSync("npm", ["run", "--silent", "typecheck"], { cwd: here, encoding: "utf8" });
  const output = `${result.stdout}${result.stderr}`;
  const rejected = output.split("\n").some(line => line.startsWith(name) && line.includes("TS2304") && line.includes("neverImportedName"));
  if (result.status === 0 || !rejected) {
    throw new Error(`typecheck self-test failed: the planted missing name in ${name} was not rejected with TS2304 (exit ${result.status})\n${output}`);
  }
  console.log(`typecheck self-test: ${name} is rejected (TS2304)`);
} finally {
  rmSync(planted, { force: true });
}
