# Security policy

## Supported versions

Security fixes go into the latest release only; older releases get no fixes.

## Reporting a vulnerability

Report it privately with **Report a vulnerability** on the repository's
[Security tab](https://github.com/tablyrocks/noriba/security/advisories/new) (GitHub private vulnerability reporting).
This is the only channel. Please do not write about a vulnerability in a public issue, discussion or pull request.

A useful report has:

- the noriba version and the OS,
- the steps to reproduce it,
- what an attacker gains.

## What to expect

- We aim to send a first answer within 7 days. noriba is maintained by a small team, so this is a target and not a promise.
- When a fix comes depends on how severe the problem is.
- Please do not disclose the problem publicly before a fix is released.
- If you want, the release notes of the fix will name you.
- There is no bug bounty.

## Scope

[`docs/security/threat-model.md`](docs/security/threat-model.md) says what noriba defends against and what it does not. These are by design and are not vulnerabilities:

- A person who knows a project's passcode can type into the terminals that joined that project, and read their screens and the title and row text of their sidebar lists unless a terminal joined with `--no-screen`.
- Another process of the same OS user can drive noriba through its local IPC.
- Malware running as your OS user, an administrator, or anyone who can read the process memory is not defended against.

A way around a limit that the threat model states (for example reading a message without the passcode, or reaching the local IPC as another OS user) is a vulnerability, and we want to hear about it.
