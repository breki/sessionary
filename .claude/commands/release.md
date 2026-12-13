---
description: Validate, review and tag a Sessionary CLI release
argument-hint: "[version override]"
---

A release bumps the core crate version, promotes the changelog and creates
an annotated tag. It does not deploy a service or publish automatically.

1. Require a clean working tree. Read `CHANGELOG.md` and the core manifest.
   Infer the version change with `cargo xtask changelog infer-bump`, unless
   the user supplied a version. Do not call unshipped changes breaking.
2. Update only the version in `crates/sessionary/Cargo.toml` and run
   `cargo update -p sessionary` to synchronize its lockfile entry. Promote
   the changelog with `cargo xtask changelog promote --version VERSION
   --date YYYY-MM-DD`, then run `cargo xtask version-sync` for opted-in docs.
3. Run `cargo xtask validate --check` and standalone `cargo xtask audit`.
   Require the relevant cross-platform CI results before claiming a tested
   release. Run `cargo xtask licenses --package sessionary --out
   target/licenses/`; shipped binaries must carry those notices and LICENSE.
4. Stage only release bookkeeping. Run `/review --staged` with all three
   reviewers, resolve blockers and rerun affected checks. Follow its final
   reviewed-tree/HEAD comparison immediately before committing. A release
   has no review exemption and cannot bless later staged changes.
5. Make the single release bookkeeping commit directly, the documented
   exception to routing through `/commit`, with subject `release: vVERSION`
   and the actual agent/model footer. Do not amend previous commits.
6. Create an annotated tag with `git tag -a vVERSION -m "Release vVERSION"`.
   If `.github/release-signers` is tracked, sign with `git tag -s` instead
   and verify with `cargo xtask verify-release-tag vVERSION`.
7. Report commit, tag, review results and validation. If tagging fails,
   preserve the release commit and report the failure; do not repeat the
   version bump. Push or publish only when the user has authorized it.
