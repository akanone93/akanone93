# SPDX-FileCopyrightText: 2026 Plux contributors
# SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
# ============================================================================
# mk/wallet-portal.mk — wallet portal gates (Bun, TypeScript)
# ============================================================================

##@ Wallet portals (Bun, TypeScript)

WALLET_PORTAL := wallet/portal

.PHONY: wallet-portal-install wallet-portal-check wallet-portal-build

wallet-portal-install: ## Install the portal packages at their locked versions
	cd $(WALLET_PORTAL) && bun install --frozen-lockfile

wallet-portal-check: wallet-portal-install ## Lint, types, tests and the kit's rules; browser tests included
	cd $(WALLET_PORTAL) && bun run policy && bun run lint && bun run types && bun run test
	cd $(WALLET_PORTAL) && bun run build && bun run e2e

wallet-portal-build: wallet-portal-install ## Build both portals
	cd $(WALLET_PORTAL) && bun run build
