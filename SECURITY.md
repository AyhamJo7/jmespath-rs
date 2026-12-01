# Security Policy

## Supported Versions

Only the latest commit on the default branch receives security fixes.

## Reporting a Vulnerability

Please report vulnerabilities privately through GitHub:
**Security tab, then "Report a vulnerability"** on this repository
(https://github.com/AyhamJo7/jmespath-rs/security/advisories/new).

**Please do not open a public issue or pull request that describes the vulnerability.**
If private reporting is unavailable, open an issue that only asks for a private contact channel and
contains no technical details.

Please include:

* A description of the vulnerability and its impact
* Steps to reproduce, or a proof of concept
* The affected commit or version
* A suggested fix, if you have one

You can expect an acknowledgement within a few days. If the issue is confirmed, a fix is released
and the report is credited unless you prefer to stay anonymous.

## Scope

Vulnerabilities in the expression parser and evaluator, the `jp` command-line tool and the
release scripts are in scope. Examples: panics or unbounded resource use on crafted
expressions or documents, and incorrect results that cross a trust boundary.

## Security Best Practices

When using jmespath-rs:

* Treat expressions from untrusted users as untrusted input and bound their size
* Pin the crate version and update through reviewed pull requests
