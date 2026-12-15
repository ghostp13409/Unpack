---
name: right-size
description: Use before starting any helper (subagent, fork, background agent, workflow step). Picks the smallest model that can do the job, so the top model is kept for the work that needs it.
---

# Right-size the helper

Before you start a helper, pick its model from this table and set it on the call. Do not let it inherit yours by default.

| The helper's job | Model |
|---|---|
| Looking things up: find files, grep, read and report, list, count, fetch a page | `haiku` |
| Routine work that is well described: a planned code change, a test, a summary, a format change, a review against a checklist | `sonnet` |
| Hard judgment: design, a tricky bug, a security review, anything where a wrong answer is expensive | your own model (leave the model unset) |

Rules:

- When unsure between two rows, take the smaller one and check its result. Going up once costs less than always starting high.
- A helper that only gathers facts for you is a lookup, even when the topic is hard.
- Say which model you picked and why in one short line.
- Never more than three helpers at the same time on this machine.
