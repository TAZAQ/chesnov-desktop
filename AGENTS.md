# Chesnov Desktop

- Use [Ponytail](https://github.com/DietrichGebert/ponytail/blob/main/skills/ponytail/SKILL.md). Keep changes small, prefer the standard library and test new behavior.
- Work on a branch. Keep a known-good commit and a reversible path for every change. Prefer squash merges and revert commits. Preserve unrelated work.
- Use the short loop in README.md for small changes. For layout edits, try live JSON first. For Rust, run `cargo quick <module>::` or `cargo quick`. Use `cargo quick-check` for intermediate feedback when needed. Check the test count so a misspelled filter cannot pass silently.
- For visual work, reuse `cargo quick --ignored peek_views` or the affected GPU test. Check the final view at 5120 × 2160. Record video only on explicit request. Skip unrelated walkthroughs, benchmarks, version bumps and packaging on intermediate iterations.
- Reuse the same Cargo caches and run one build at a time. Use `cargo quick-build` only for local playtesting. Keep developer builds out of releases. Before a merge or release run the full checks in README.md, including the extracted executable on Windows. Use normal optimized builds for performance claims. Report which checks actually ran.
- Keep routine builds unprivileged. Never run code from a public PR on a personal runner. Keep future diagnostic MCP controls out of release builds.
- Before a significant Windows change, follow RECOVERY.md. Require a verified fresh restore point, an independent recovery path and a tested inverse for the exact change. Stop if any is missing. Update recovery instructions alongside the change.
