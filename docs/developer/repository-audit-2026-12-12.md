# Initial repository audit

Baseline: `c7e24046a0041f28c01529911cbff6a898ad16e1`.
Artisan, Red Team and Fresh Reader ran sequentially as separate read-only
agents against an immutable copy of the complete committed repository.
Unfinished session-inventory work was excluded.

## Findings

The audit found one P1 and four P2 correctness/security issues, all in
inherited tooling or deployment documentation. They were subsequently addressed by the lean CLI implementation:

- Cache cleanup can traverse a linked cleanup root and delete unrelated
  files. The unused cleanup command was removed.
- The stop-hook Boolean guard could bypass validation. It now parses JSON
  in tested Rust code and skips only for the true Boolean.
- Deployment recovery did not implement rollback. Remote deployment tooling
  was removed from this local-only application.
- Development-port cleanup could terminate other servers. Port-killing
  scripts were removed; browser tests start no application servers.
- Deployment instructions disagreed with the shipped service. The unused
  deployment guide and service were removed.

Artisan found no additional application-scaffold craftsmanship defects.
The shared-library test coupling it identified is removed when Sessionary
uses the published library instead of copying its source.

Fresh Reader also identified wrong environment-variable prefixes, unclear
manual port configuration, a nonexistent local library-release procedure,
overstated stop-hook coverage and contradictory TDD instructions. The
dependency/workflow correction addresses these documentation problems.
The obsolete deployment guide was removed.

## Limits

This was a static audit of the scaffold, application entry points, web and
frontend configuration, CI, hooks, deployment, cleanup and agent workflows.
It was not a destructive cleanup test, remote deployment, Windows runtime
test, or exhaustive proof of every inherited helper. The separate mandatory
review of each proposed commit still applies.
