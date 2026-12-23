# ============================================================================
# mk/wallet-errors.mk — the register of errors of the wallet system
# ============================================================================

.PHONY: wallet-errors-gen wallet-errors-check wallet-errors-rust-check wallet-errors-clients-check

WALLET_ERRORS_CARGO := cd wallet/backend && env -u MAKEFLAGS -u MFLAGS cargo
WALLET_ERRORS_RUN   := $(WALLET_ERRORS_CARGO) run --quiet --locked -p kit-errors --features generator --bin errors-gen -- ..

wallet-errors-gen: ## Write the register of errors and its clients from the documents
	$(WALLET_ERRORS_RUN)

wallet-errors-check: wallet-errors-rust-check wallet-errors-clients-check ## Fail if the register of errors differs from the documents or its generator or clients are wrong

wallet-errors-rust-check:
	$(WALLET_ERRORS_RUN) --check
	$(WALLET_ERRORS_CARGO) clippy --locked -p kit-errors --all-targets --all-features -- -D warnings
	$(WALLET_ERRORS_CARGO) test --locked -p kit-errors --all-features

# TypeScript comes from the packages of the portals; the Dart test needs no package.
wallet-errors-clients-check: wallet-portal-install
	wallet/portal/node_modules/.bin/tsc -p wallet/errors/test
	cd wallet/errors/test && bun test
	dart analyze --fatal-infos wallet/errors
	dart wallet/errors/test/errors_test.dart
