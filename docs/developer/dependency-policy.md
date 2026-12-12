# Dependency cooldown

Normal dependency additions and upgrades must be at least 14 days old and
must not be yanked. The rustbase dep-age gate runs before compilation in
validation and in CI. It checks changes relative to the base commit, not
every existing dependency on every run.

The initial scaffold did not receive a full publication-age audit before
its first commit. A follow-up audit on 12 December 2026 checked all 386
unique registry versions in the three lockfiles. It found 14 fresh versions
and one yanked Rust version. The dependency correction pins compatible aged
versions where safe. It retains the explicit exceptions in `.dep-age-allow`:

- `serde_json` repairs three confirmed deserialization advisories.
- `minimatch` repairs a confirmed advisory affecting the newest aged
  version. The safe version was already present in the bootstrap lockfile.
- `pin-project-lite` has no compatible non-yanked aged version. Its new
  version must be adopted only after this waiver is committed and pushed.

Each exception states its reason and expiry. These are visible exceptions,
not evidence that every package is 14 days old. Remove expired entries once
their versions clear the cooldown. Waivers must be on the base branch
before adopting a fresh version; do not combine a new waiver and that
adoption in one push.

Local checks use `SESSIONARY_DEP_AGE_ALLOW` only for an explicitly reviewed
temporary exception. CI also accepts that maintainer-set repository variable.
Prefer the committed file so the justification is auditable.
