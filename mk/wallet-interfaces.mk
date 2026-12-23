# SPDX-FileCopyrightText: 2026 Plux contributors
# SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

# Registers, interfaces and fakes of the wallet modules, written from their
# documents and .proto files (DLV-004, DLV-007). Runs from the repository root.

BUF ?= buf

WALLET_IMAGE := $(CURDIR)/wallet/backend/target/interfaces.json

# $(call wallet_contract,<arguments>)
define wallet_contract
	@mkdir -p $(dir $(WALLET_IMAGE))
	@"$(BUF)" build wallet/proto -o "$(WALLET_IMAGE)"
	@cd wallet/backend && cargo run --quiet --locked -p kit-contract \
		--bin contract-gen -- .. "$(WALLET_IMAGE)" $(1)
endef

.PHONY: wallet-registers wallet-registers-check wallet-fakes-check

wallet-registers: ## Write registers, interfaces and fakes of the wallet modules
	$(call wallet_contract)

wallet-registers-check: ## Fail if registers, interfaces or fakes are out of date
	$(call wallet_contract,--check)

# What cargo builds each program from: one file for each workspace that exists.
WALLET_METADATA := $(CURDIR)/wallet/backend/target/metadata

wallet-fakes-check: ## Fail if a program of the wallet system contains a fake (DLV-007)
	@mkdir -p "$(WALLET_METADATA)"
	@set -e; set --; for ws in $(WALLET_WORKSPACES); do \
		[ -f "$$ws/Cargo.toml" ] || continue; \
		file="$(WALLET_METADATA)/$$(basename "$$ws").json"; \
		(cd "$$ws" && cargo metadata --format-version 1 --locked) > "$$file"; \
		set -- "$$@" "$$file"; \
	done; \
	cd wallet/backend && cargo run --quiet --locked -p kit-contract \
		--bin contract-gen -- --fakes "$$@"
