# Coding rules

These rules apply throughout development.

## **4.1. Development workflow**

For every individual task:

1. Read the relevant upstream documentation.
2. Inspect the existing project.
3. Identify the smallest necessary change.
4. Implement only that change.
5. Format the code.
6. Compile the affected component.
7. Run relevant tests.
8. Review the change for security problems.
9. Review unnecessary memory allocations.
10. Review unnecessary CPU operations.
11. Review dependency changes.
12. Remove unused code.
13. Record the result.
14. Commit the change.
15. Proceed to the next task.

If a task fails, fix that task before continuing.

Do not conceal failures, suppress compiler warnings to make builds pass, or mark untested functionality as completed.

## **4.2. Coding rules**

- Prefer safe Rust.
- Use `#![forbid(unsafe_code)]` wherever possible.
- Isolate necessary `unsafe` code in dedicated FFI modules.
- Document every unsafe block with its safety invariants.
- Prefer standard-library functionality.
- Prefer static dispatch over dynamic dispatch where appropriate.
- Avoid unnecessary heap allocations.
- Avoid unnecessary cloning.
- Avoid unnecessary string conversions.
- Use borrowed data where practical.
- Avoid unnecessary reference counting.
- Avoid global mutable state.
- Use bounded channels.
- Avoid unbounded collections containing external data.
- Use checked arithmetic for untrusted sizes and offsets.
- Never use `unwrap()` or `expect()` on untrusted input.
- Never execute shell commands containing user-controlled arguments.
- Never implement custom cryptography.
- Never implement a custom video or subtitle parser.
- Never implement a custom URL parser.
- Never implement the D-Bus wire protocol manually.
- Never expose arbitrary MPV commands to IPC.
- Never remove security checks for performance.
- Never introduce speculative functionality.

Use Rust formatting conventions, four-space indentation and descriptive identifiers. Prefer standard-library code. Add dependencies only for demonstrated requirements. Record actual verification results for every task.

## Playback follow-up

The maintainer's requests for subtitle timing, brief control feedback, mouse-wheel volume, and session-only speed and sound settings are tracked as T221–T224 in the [post-test follow-up tasks](TASKS.md#post-test-follow-up-tasks).
