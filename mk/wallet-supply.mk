# SPDX-FileCopyrightText: 2026 Plux contributors
# SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
# ============================================================================
# mk/wallet-supply.mk — supply chain of the wallet system
# ============================================================================
# Runs from the root of the repository, through the Makefile or alone with
# `make -f mk/wallet-supply.mk <target>`. `wallet-supply` and `wallet-store`
# need crates.io and the advisory database; a build from the store needs none.

.PHONY: wallet-supply wallet-supply-test wallet-supply-learn wallet-store wallet-secrets

WALLET_LOCKS    := $(sort $(wildcard wallet/*/Cargo.lock))
WALLET_DENY     ?= cargo-deny
# The version that wallet/supply-chain/approved.toml names under [tools].
WALLET_DENY_PIN := $(shell sed -n 's/^cargo-deny = "\(.*\)"$$/\1/p' wallet/supply-chain/approved.toml)
WALLET_GITLEAKS ?= $(or $(GITLEAKS),gitleaks)

##@ Wallet supply chain

wallet-supply: wallet-supply-test ## Approved libraries, licences, sources and published weaknesses (SCR-100, SCR-101)
	python3 -B wallet/supply-chain/check.py
	@found=$$($(WALLET_DENY) --version 2>/dev/null || true); [ "$$found" = "cargo-deny $(WALLET_DENY_PIN)" ] || { \
		echo "✗ needs cargo-deny $(WALLET_DENY_PIN), found: $${found:-none}; install it with" >&2; \
		echo "  cargo install --locked cargo-deny --version $(WALLET_DENY_PIN)" >&2; exit 1; }
	@set -e; for lock in $(WALLET_LOCKS); do \
		echo "── $${lock%/Cargo.lock}: cargo-deny"; \
		$(WALLET_DENY) --locked --manifest-path "$${lock%.lock}.toml" --config wallet/deny.toml check; \
	done

wallet-supply-test: ## Test the checks of the supply chain, without a network
	cd wallet/supply-chain && python3 -B -m unittest -q supply_test

wallet-supply-learn: ## Add new indirect libraries to known.toml after they were looked at (SCR-113)
	python3 -B wallet/supply-chain/store.py learn

wallet-store: ## Fill wallet/.store and refuse versions younger than 14 days (SCR-105)
	wallet/scripts/store.sh fill

# Looks at a copy of all files that git holds or would take up, so that nothing
# in an ignored folder hides a finding and nothing there causes one.
wallet-secrets: SHELL := bash
wallet-secrets: ## Search all wallet files for secrets (SCR-103)
	@copy=$$(mktemp -d) && trap 'rm -rf "$$copy"' EXIT && \
	git ls-files -z --cached --others --exclude-standard -- wallet | \
		while IFS= read -r -d '' file; do [ ! -f "$$file" ] || printf '%s\0' "$$file"; done | \
		xargs -0 cp --parents -t "$$copy" && \
	$(WALLET_GITLEAKS) dir "$$copy/wallet" --config .gitleaks.toml --redact --verbose --no-banner
