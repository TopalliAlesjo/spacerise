# Security

Spacerise deletes files, so bugs in its safety checks are security issues.

## Reporting

Please report problems privately through GitHub's
[security advisories](https://github.com/TopalliAlesjo/spacerise/security/advisories/new)
("Report a vulnerability") rather than in a public issue. Include the OS, the version
(`spacerise --version`) and the steps or rule that led to a path being cleaned that should
not have been.

## In scope

- A path the safety guard should refuse but approves (system folders, other users, credentials,
  tracked git files, cloud-only files, ...).
- A way for a rule file to run a command or reach outside the documented variables.
- Following a symbolic link during scanning or cleaning.
- Any network access.

## Design

The safety model is described in the README ("Why it's safe") and in
[DECISIONS.md](DECISIONS.md) (D22 to D27). Its tests are in `core/tests/safety.rs`.
