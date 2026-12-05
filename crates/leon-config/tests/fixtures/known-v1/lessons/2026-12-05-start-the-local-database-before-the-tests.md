---
kind: lesson
about: atlas
date: 2026-12-05
source: user, flow "Retry time on the alert"
status: kept
---
Start the local database before the tests.

Why: the tests read its schema; without it they fail with a
connection error that looks like a code bug.
