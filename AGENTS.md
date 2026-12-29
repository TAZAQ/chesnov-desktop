# Chesnov Desktop

- Use [Ponytail](https://github.com/DietrichGebert/ponytail/blob/main/skills/ponytail/SKILL.md). Keep changes small, prefer the standard library and test new behavior.
- Work on a branch. Keep a known-good commit and a reversible path for every change. Prefer squash merges and revert commits. Preserve unrelated work.
- Run the checks in README.md. For release builds, verify the extracted executable on Windows. Report which checks actually ran.
- Keep routine builds unprivileged. Never run code from a public PR on a personal runner. Keep future diagnostic MCP controls out of release builds.
- Before a significant Windows change, follow RECOVERY.md. Require a verified fresh restore point, an independent recovery path and a tested inverse for the exact change. Stop if any is missing. Update recovery instructions alongside the change.
