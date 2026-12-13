# Template feedback

## Open divergences

### tf-2026-12-12-preserve-the-lean-cli-architecture-and-mandatory -- Preserve the lean CLI architecture and mandatory commit reviews

Sessionary deliberately keeps only the Rust CLI, generated HTML assets and
browser-test tooling. Do not reintroduce a framework frontend, application
server, remote deployment, cache cleaner or copied shared-library crates.
Use the published rustbase-xtask crate and preserve the mandatory three-agent
commit/release review procedure in the project canon.

## Resolved

### tf-2026-12-12-use-published-shared-tooling-instead-of-copied-l -- Use published shared tooling instead of copied library crates

Removed the copied rustbase-xtask and unused rustbase-updater source trees.
The downstream project pins and consumes the published rustbase-xtask crate;
shared library maintenance and publication remain upstream responsibilities.

## Suggestions to flow back to the template

None.
