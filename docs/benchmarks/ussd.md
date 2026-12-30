# P17 — USSD: key presses, Plux time and the executor

The budgets of `NFR-050` to `NFR-054`, how they are measured, and the figures
so far. **The reference run on the reference node is open**, so no requirement
is closed by this file and no baseline is committed.

## Method

`make bench-ussd` runs two tests of `backend/internal/ussd/ussdbench`.

- **Key presses** (`NFR-050` to `NFR-052`). The operator simulator drives a
  full session: dial, the menu with a list loaded from the backend, a call to
  the backend, the PIN, the result and the end, four key presses in all. 200
  people do so at once while presses are offered at a fixed rate
  (`USSD_RATE`, 1,000 per second; `USSD_SECONDS`, 20). The upstream is a stub
  that waits `USSD_UPSTREAM_MS` (100 ms) before it answers; that wait is taken
  out of each press (`NFR-052` excludes the institution's time). The run
  reports the rate served and p50, p95 and p99, and fails below 1,000 per
  second or above 150 ms p95.
- **Executor** (`NFR-053`). One press runs a graph of 100 `trackEvent` steps,
  which do next to nothing, and draws the screen again. The time of the press
  divided by 100 is one sample, of 2,000; the test fails above 20 µs p95.
  `BenchmarkActionStep_NFR_053` gives the mean and the allocations.

The handler is the role's own, with routing, the guards of `USSD-040`, the
identity of the person and the sealing of the PIN. The institution's auth
delegate, the API and the audit log answer inside the test, and the cache is
the one in memory; the gateway, the database and the network are left out.
Every session is of a new person and the sessions are spread over ten short
codes, so that no limit per number or per code turns one away.

## Figures so far

Taken in a development container with 4 CPUs: on 2026-12-24 **while other builds
and tests were loading it** (load average 5 to 25), and on 2026-12-30 with
nothing else running. They are not a baseline and nothing is compared with them.

| Run | Served per second | p50 | p95 | p99 |
|---|---|---|---|---|
| 1,000 offered, nothing else running, the role's handler | 1,003 | 1.2 ms | 4.2 ms | 11.6 ms |
| 1,000 offered, load 5, the role's handler | 1,001 | 5.3 ms | 54 ms | 90 ms |
| 1,000 offered, load 5–6, the role's handler | 963 | 1.5 ms | 172 ms | 288 ms |
| 1,000 offered, load 16–25, a stand-in for the handler | 780 | 6.4 ms | 697 ms | 1,109 ms |
| 1,000 offered, load 8–9, a stand-in for the handler | 1,002 | 0.7 ms | 5.3 ms | 19 ms |

| Executor, per action step | p50 | p95 | p99 |
|---|---|---|---|
| nothing else running | 3.4 µs | 10.4 µs | 15.7 µs |
| load 16–25 | 3.9 µs | 65 µs | 124 µs |
| load 8–9 | 3.9 µs | 33 µs | 70 µs |
| load 5 | 5.0 µs | 18 µs | 42 µs |
| load 5–6 | 5.3 µs | 50 µs | 99 µs |

Mean from the Go benchmark: 10.7 µs per step, 303 kB and 2,585 allocations per
press of 100 steps. **With nothing else running, `NFR-050`, `NFR-052` and `NFR-053` are met.** On
the loaded machine the 20 µs p95 of `NFR-053` was met in one run of four, and the
150 ms p95 of `NFR-052` missed in one of the two runs with the role's handler. In a mutex profile of the role's
handler nearly all the waiting is for the lock of the cache in memory, which
removes expired entries while it holds it; Valkey does not work that way.
The run without load says that the rest of the tail was the machine's load.

## Loss of an instance (`NFR-054`)

`TestAnInstanceDiesInAStep_NFR_054` runs two instances of the role's handler on
one cache. The first is cut off from the cache while its call to the backend,
which has already done the work, has not returned. The gateway delivers the
reply again to the second after the claim has run out: the session goes on, the
backend receives two requests with one idempotency key and does the work once.

## A flood of dials (`USSD-040`)

`TestAFloodOfDials_USSD_040` sends 200 dials at once to an instance that may
answer 4 events at a time, while 20 people are in a session. All 20 finish
theirs; of the flood at most 4 get in, and the others are told that the service
is busy, without a request to the backend.

## Open

- The reference run (hardware, Valkey), and with it the
  committed baseline and the regression guard of `QA-007`.
- `NFR-051` (2,000 per second, SHOULD): `make bench-ussd USSD_RATE=2000`.
