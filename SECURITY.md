# Security

ClickWing controls other apps on your Mac, so security reports get priority.

## Reporting a vulnerability

Use GitHub's private vulnerability reporting: on this repository, open the **Security** tab and choose **Report a vulnerability**. Please do not open a public issue.

You get a first reply within 3 working days.

## What helps

- The ClickWing version, the macOS version, and the engine and model in use.
- The steps, and what happened against what you expected.
- Whether a confirmation panel appeared, and what it said.

## Scope

In scope: anything that lets a model, a web page, another app or another local process make ClickWing act without the checks in the policy gate, read a protected app or a secure field, or leave screen content on disk after a turn ends. The threat model is in `specs/ClickWing build spec.md`.

Development builds skip the bridge socket's signature check and show a "Development build" label in the menu. Reports against that gap in a development build are out of scope.
