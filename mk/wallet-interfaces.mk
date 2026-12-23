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
	@cd wallet/backend && cargo run --quiet -p kit-contract --features generator \
		--bin contract-gen -- .. "$(WALLET_IMAGE)" $(1)
endef

.PHONY: wallet-registers wallet-registers-check

wallet-registers: ## Write registers, interfaces and fakes of the wallet modules
	$(call wallet_contract)

wallet-registers-check: ## Fail if registers, interfaces or fakes are out of date
	$(call wallet_contract,--check)
