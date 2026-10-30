import { execFileSync } from "node:child_process";
import { expect } from "@playwright/test";
import type { Locator } from "@playwright/test";

export type Policy = {
  workspace_default: "Only me" | "Topic members" | null;
  topic_default: "Only me" | "Topic members" | null;
  effective_default: "Only me" | "Topic members" | null;
  source: "Workspace default" | "Topic default" | null;
  can_edit: boolean;
};

export function getPolicy(cli: string, handle: string, topic?: string): Policy {
  return JSON.parse(execFileSync(cli, ["admin", "sharing", "default", "get", "--as", handle, ...(topic ? ["--topic", topic] : [])], {
    encoding: "utf8", env: process.env, stdio: ["ignore", "pipe", "pipe"],
  }));
}

export async function expectSharingSelection(target: Locator, label: "Audience" | "Visibility", policy: Policy) {
  const audience = policy.effective_default;
  expect(audience).toBe(policy.topic_default ?? policy.workspace_default);
  expect(policy.source).toBe(policy.topic_default !== null ? "Topic default" : policy.workspace_default !== null ? "Workspace default" : null);
  const selection = target.getByRole("combobox", { name: label, exact: true });
  const value = audience === null ? "" : label === "Audience" ? audience : audience === "Only me" ? "Holder" : "TopicMembers";
  await expect(selection).toHaveValue(value);
  await expect(selection.locator("option:checked")).toHaveText(audience ?? "Choose explicitly");
  await expect(target.locator('[data-component="sharing-default-source"]')).toHaveText(audience === null
    ? "No sharing default is set. Choose explicitly."
    : `Default: ${audience} · ${policy.source}. You can change this selection.`);
}
