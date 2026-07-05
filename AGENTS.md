# AGENTS.md

> Operating instructions for AI coding agents working in this repository.
> Treat this file as authoritative. An explicit user prompt overrides it only for that specific request.

## Repository overview


## Conventions


## Workflow

1. **Clarify before acting.** Before executing any request, first restate it in precise, technical, and professional English to lock down scope. Convert vague or informal input into concrete, unambiguous requirements, then proceed.
2. **Verify context.** Read the target file before editing. Anticipate downstream effects — broken links, dependent Dataview queries, orphaned attachments.
3. **Minimal diff.** Make the smallest correct change. Do not reformat, reorder, or rewrite content outside the explicit scope of the request.

## Git & commits

- Commit only when explicitly requested by the user.
- **Do not include a `Co-Authored-By` trailer, a `Generated with …` attribution, or any similar sign-off section.** Commit messages must contain the subject line and body only.

## Safety

- Never overwrite, delete, or move a file without first confirming its context and backlinks.
- Prefer reversible edits over destructive ones.
