---
kind: profile
about: atlas
date: 2026-12-04
source: discovery, flow "Discover League"
status: kept
---
Match results API.

Called: "the API", "results".
Owns: matches, results, the match.finished event.
Uses: stats, mercury, hermes (worker/results.py).

## Where things are
- Match lifecycle: services/match.go
- Public API: api/openapi.yaml

## Contracts
- api/openapi.yaml
- events/

## Uses
- stats, for standings: clients/stats.go
- mercury, for payments: clients/mercury.go

## Build and test
make test (needs the local database)

## Runs
production from main, staging from staging

## Guides
AGENTS.md, docs/contracts.md

## Learned
- 2026-12-05 The event is built in services/match.go.
