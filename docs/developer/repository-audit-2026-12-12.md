# Initial repository audit

Baseline: `c7e24046a0041f28c01529911cbff6a898ad16e1`.
Artisan, Red Team and Fresh Reader ran sequentially as separate read-only
agents against an immutable copy of the complete committed repository.
Unfinished session-inventory work was excluded.

## Findings

The audit found one P1 and four P2 correctness/security issues, all in
inherited tooling or deployment documentation. They remain open in
`docs/developer/redteam-log.md`:

- Cache cleanup can traverse a linked cleanup root and delete unrelated
  files. Do not use the inherited cleanup command until repaired.
- The stop-hook Boolean guard can bypass all fast validation checks.
- Deployment recovery does not implement its advertised rollback.
- Development-port cleanup can terminate a different project's servers.
- Deployment instructions disagree with loopback binding, resource limits
  and release prerequisites.

Artisan found no additional application-scaffold craftsmanship defects.
The shared-library test coupling it identified is removed when Sessionary
uses the published library instead of copying its source.

Fresh Reader also identified wrong environment-variable prefixes, unclear
manual port configuration, a nonexistent local library-release procedure,
overstated stop-hook coverage and contradictory TDD instructions. The
dependency/workflow correction addresses these documentation problems.
Deployment-guide issues remain open as recorded above.

## Limits

This was a static audit of the scaffold, application entry points, web and
frontend configuration, CI, hooks, deployment, cleanup and agent workflows.
It was not a destructive cleanup test, remote deployment, Windows runtime
test, or exhaustive proof of every inherited helper. The separate mandatory
review of each proposed commit still applies.
