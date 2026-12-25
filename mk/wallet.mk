# SPDX-FileCopyrightText: 2026 Plux contributors
# SPDX-License-Identifier: Apache-2.0

# ============================================================================
# mk/wallet.mk — gates of the wallet system's Cargo workspaces
# ============================================================================
# Included by the Makefile. Not part of the root `check`. CRATE=<name> limits a
# target to one crate. A workspace that does not exist yet is skipped. The tests
# of reqcheck refuse a list that differs from theirs, and any crate outside it.

.PHONY: wallet-fmt wallet-fmt-check wallet-lint wallet-build wallet-test wallet-check

WALLET_WORKSPACES := wallet/proofs wallet/backend wallet/guard wallet/watch wallet/recovery
CRATE             ?=

# $(call wallet_each,<cargo arguments>,<all members flag>,<trailing arguments>)
# Runs cargo in every workspace, or in those that hold CRATE. Fails when no
# workspace ran, so that a mistyped CRATE never passes.
define wallet_each
@ran=0; for ws in $(WALLET_WORKSPACES); do \
	[ -f "$$ws/Cargo.toml" ] || continue; \
	if [ -n "$(CRATE)" ]; then \
		grep -rqxF 'name = "$(CRATE)"' --include=Cargo.toml --exclude-dir=target "$$ws" || continue; \
		sel='-p $(CRATE)'; \
	else sel='$(2)'; fi; \
	echo "── $$ws: cargo $(1) $$sel $(3)"; \
	(cd "$$ws" && env -u MAKEFLAGS -u MFLAGS cargo $(1) $$sel $(3)); ran=1; \
done; \
[ "$$ran" = 1 ] || { echo "✗ no wallet workspace holds CRATE=$(CRATE)" >&2; exit 1; }
endef

##@ Wallet system

wallet-fmt: ## Format the wallet Rust code (QLT-051)
	$(call wallet_each,fmt,--all)

wallet-fmt-check: ## Fail if wallet Rust code is not formatted (QLT-051)
	$(call wallet_each,fmt,--all,--check)

wallet-lint: ## Lint the wallet crates with clippy, warnings are errors (QLT-051, ARC-090)
	$(call wallet_each,clippy --locked --all-targets,--workspace,-- -D warnings)

wallet-build: ## Build the wallet crates
	$(call wallet_each,build --locked,--workspace)

wallet-test: ## Test the wallet crates
	$(call wallet_each,test --locked,--workspace)

# One after the other, also under `make -j`.
wallet-check: wallet-errors-check ## All wallet gates: format, lint, build, test, registers, fakes
	@"$(MAKE)" wallet-fmt-check
	@"$(MAKE)" wallet-lint
	@"$(MAKE)" wallet-build
	@"$(MAKE)" wallet-test
	@"$(MAKE)" wallet-registers-check
	@"$(MAKE)" wallet-fakes-check
