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

cosmobase 빌드/삭제 규칙: compose의 프로젝트별 CARGO_TARGET_DIR을 상속한다. /mnt/build/cargo와 /mnt/build/cargo-ra는 retired regular-file tripwire이며 재생성·unlink 금지. docs의 /mnt/build/cargo-kr-law-mcp-server는 현행이다. 이전 transcript의 hard-coded shared target 명령을 재사용하지 않는다. 한 checkout에는 cargo-running agent 하나만 둔다. 추가 동시 빌드는 owning container 안의 /mnt/build/wt-<proj>-<name>와 전용 /mnt/build/cargo-<proj>-wt-<name>를 사용하고 그 세션만 export한다. RA는 cargo.targetDir:true. bare cargo clean, cargo sweep, rm -rf /mnt/build/cargo* 금지. owner 승인으로 cargo/테스트/RA·자동 재시작을 멈추고 owning container 또는 host의 소유 checkout에서 자기 target만 /mnt/build/bin/cargo-clean-safe <정확한 물리 target>으로 정리한다(host target은 --host 필요). legacy/shared retirement audit만 host에서 실행한다. 10 GiB 초과 target의 safe-clean과 두 retired 경로 삭제에는 P4 단계 4의 launch freeze·PSI/D-state 감시·io full avg10 ≤5% 시작 조건·단일 삭제·balance/다른 삭제와 비중첩을 모두 적용한다. clean은 RA 하위 산출물도 지우며 helper가 mkdir -p와 CACHEDIR.TAG로 물리 target을 복원한다. /mnt/build/sccache는 host cache로 삭제 금지. 전체 규칙: ~/Projects/DEVCONTAINERS.md.
