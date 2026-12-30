# SPDX-FileCopyrightText: 2026 Plux contributors
# SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

# ============================================================================
# mk/wallet-plan.mk — state of the wallet system's build plan
# ============================================================================
# Use alone with `make -f mk/wallet-plan.mk wallet-plan`. Every branch that is
# known locally or at the remote claims its step.

.PHONY: wallet-plan

wallet-plan: ## State of every step of the wallet build plan (DLV-003)
	@branches=$$(git for-each-ref --format='--branch %(refname:short)' refs/heads refs/remotes) && \
		cd wallet/backend && cargo run --quiet -p reqcheck -- plan $$branches
