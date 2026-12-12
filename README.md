# Sessionary

**Find where you left off.**

A local inventory of Codex and Claude Code sessions, with searchable,
sortable HTML reports showing recent activity and Git working-tree status.

## Status

This is an initial project scaffold. Session discovery and report generation
are not implemented yet. The binaries currently run rustbase starter examples.

## Planned interface

```text
sessionary list          # local session inventory
sessionary list --json   # structured output
sessionary report        # self-contained HTML snapshot
sessionary serve         # optional loopback-only live view
```

Reports will include provider, title, last activity, repository, worktree,
current branch, and staged, modified, untracked and conflicted file counts.
Search, sorting and filtering will work offline in the generated HTML.

See [the initial design](docs/design.md) for scope and data semantics.

## Privacy

Collection stays on the local machine. No accounts, telemetry, cloud service,
or cross-machine synchronization are planned. Exported reports contain
private metadata and should remain local. Development uses synthetic data;
real sessions, transcripts, reports and machine configuration must never be
committed.

## Development

Requires stable Rust. The inherited optional web scaffold uses Node.js 22+.

```bash
cargo xtask check
cargo xtask test
cargo xtask clippy
cargo xtask validate
cargo run -p sessionary -- --help
```

The full quality pipeline also requires the tools documented in CLAUDE.md,
including cargo-llvm-cov, code-dupes, cargo-deny, and frontend dependencies.

## Template origin

Initialized from the public [rustbase template](https://github.com/breki/rustbase).
The exact source commit is recorded in `.template-sync.toml`. The initial
commit contains a sanitized source snapshot, without upstream Git history or
unrelated project records. Shared rustbase libraries retain their upstream
names and license notices.

## License

MIT. See [LICENSE](LICENSE).
