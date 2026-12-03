# ZERO Development Workflow

This document records the owner's preferred workflow for diagnostics and long-running development sessions.

## Complete diagnostic output

Effective 2026-12-03:

- When a diagnostic or build command may produce long output, redirect its **complete stdout and stderr** to a timestamped log file. Do not rely on terminal scrollback.
- Preserve the full output, including warnings and errors. Do not pipe through `tail`, `head`, `grep` or another filter as the only capture.
- Preserve and report the real exit status, including when output is redirected or commands are grouped.
- Keep terminal output concise: report the result, exit status, exact log path and a small useful tail/summary.
- Use a stable, shareable location outside the Git working tree by default, such as `$HOME/zero-diagnostics/` or the task's existing isolated lab directory.
- Include a timestamp and task identifier in filenames. Avoid overwriting earlier evidence.
- When useful, capture command lines, environment/tool versions and start/end timestamps in the same log or a companion manifest.
- Keep generated logs and diagnostic artifacts out of Git unless the project explicitly requires a committed, reviewed evidence artifact.
- For user-side testing, provide one consolidated script where practical, rather than repeated small command batches. Ask the user to share the resulting complete log file.

## Shell-safe capture pattern

For Bash:

```bash
#!/usr/bin/env bash
set -u
LOG_DIR="$HOME/zero-diagnostics"
mkdir -p "$LOG_DIR"
LOG="$LOG_DIR/task-$(date +%Y%m%d-%H%M%S).log"

{
  printf '===== START =====\n'
  date --iso-8601=seconds
  printf '===== COMMANDS / OUTPUT =====\n'
  # Place the complete diagnostic command sequence here.
} >"$LOG" 2>&1
status=$?

printf 'Diagnostic exit code: %s\n' "$status"
printf 'Full output: %s\n' "$LOG"
tail -n 30 "$LOG"
exit "$status"
```

For Fish or other shells, use the equivalent redirection while ensuring the original command's exit status is captured before running summary commands.
