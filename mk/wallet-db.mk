# SPDX-FileCopyrightText: 2026 Plux contributors
# SPDX-License-Identifier: Apache-2.0

# ============================================================================
# mk/wallet-db.mk — the database kit of the wallet system
# ============================================================================

.PHONY: wallet-db-test wallet-db-lint

WALLET_DB_DIR := $(dir $(lastword $(MAKEFILE_LIST)))../wallet/backend
# The container that the tests start; it ends with them, also when they are killed.
WALLET_DB_CONTAINER ?= wallet-kit-db

wallet-db-test: ## Test the database kit against PostgreSQL in a container (ARC-003, ARC-020, PRF-011)
	cd $(WALLET_DB_DIR) && WALLET_DB_CONTAINER=$(WALLET_DB_CONTAINER) \
		env -u MAKEFLAGS -u MFLAGS cargo test --locked -p kit-db

wallet-db-lint: ## Lint the database kit, warnings are errors
	cd $(WALLET_DB_DIR) && env -u MAKEFLAGS -u MFLAGS \
		cargo clippy --locked -p kit-db --all-targets -- -D warnings
