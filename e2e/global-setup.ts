import { randomBytes } from "node:crypto";
import { connectorSecret, gitSecretFile, slackSecretFile } from "./support";

/**
 * The operator's baseline secrets for the Git and Slack connections, installed once before any spec runs. `connectors check` (the credentials
 * spec) reports every configured connection, so a deployment whose Git or Slack connection has no secret file fails it whichever spec runs
 * first; the Git spec installs its own random token over its baseline one, and nothing removes the file afterwards. Runs without a secrets volume (the pilot
 * profile) have no connector credentials to provision.
 */
export default function globalSetup(): void {
  if (!process.env.IDEAPOT_E2E_CONNECTOR_SECRETS_DIR) return;
  connectorSecret(gitSecretFile, `ideapot-baseline-${randomBytes(16).toString("hex")}`);
  connectorSecret(slackSecretFile, `ideapot-baseline-${randomBytes(16).toString("hex")}`);
}
