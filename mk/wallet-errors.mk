# ============================================================================
# mk/wallet-errors.mk — the register of errors of the wallet system
# ============================================================================

.PHONY: wallet-errors-gen wallet-errors-check

WALLET_ERRORS_RUN := cd $(dir $(lastword $(MAKEFILE_LIST)))../wallet/backend && \
	cargo run --quiet -p kit-errors --features generator --bin errors-gen -- ..

wallet-errors-gen: ## Write the register of errors and its clients from the documents
	$(WALLET_ERRORS_RUN)

wallet-errors-check: ## Fail if the register of errors differs from the documents
	$(WALLET_ERRORS_RUN) --check
