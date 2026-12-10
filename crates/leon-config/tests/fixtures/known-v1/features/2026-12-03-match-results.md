---
kind: feature
about: all
date: 2026-12-03
source: discovery
status: kept
reviewer: hermes
---
Match results: atlas publishes, hermes alerts, stats ranks.

atlas emits match.finished (events/match_finished.json); hermes
sends the alert (worker/results.py); stats updates the standings
(jobs/standings.py).
