# ============================================================================
# mk/ussd.mk — the USSD channel: its tests and benchmark
# ============================================================================
# Included by the Makefile. A change to this file runs the ussd and
# bench-ussd jobs on a pull request (ci/affected.json, ADR-0043).

.PHONY: test-ussd bench-ussd

##@ USSD

# The packages of the text channels. The session suite (textchantest) and the
# adapter contract suite (adaptertest) run as part of their packages' tests;
# ussdbench holds the full flow and the loss of an instance.
USSD_PKGS = ./internal/textrt/... ./internal/textchan/... ./internal/textrun/... ./internal/ussd/...

test-ussd: ## Run the tests of the text channels with the race detector (needs cgo)
	cd backend && CGO_ENABLED=1 $(GO) test -race -timeout $(GO_TEST_TIMEOUT) $(USSD_PKGS)

# The rate of key presses offered, per second, and the delay of the stubbed
# upstream, which is taken out of Plux's time.
USSD_RATE        ?= 1000
USSD_SECONDS     ?= 20
USSD_UPSTREAM_MS ?= 100

# Verifies: NFR-050, NFR-052, NFR-053.
bench-ussd: ## Drive the USSD simulator at a fixed rate and measure the executor per action step; prints JSON (USSD_RATE=1000; fails below NFR-050, or above NFR-052 or NFR-053)
	cd backend && PLUX_BENCH_USSD=1 PLUX_BENCH_USSD_RATE=$(USSD_RATE) PLUX_BENCH_USSD_SECONDS=$(USSD_SECONDS) PLUX_BENCH_USSD_UPSTREAM_MS=$(USSD_UPSTREAM_MS) \
		$(GO) test -count=1 -timeout 15m -run 'TestBench' -v ./internal/ussd/ussdbench
