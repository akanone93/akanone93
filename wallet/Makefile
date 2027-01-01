# SPDX-FileCopyrightText: 2026 Plux contributors
# SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

# Targets of the wallet part, run as make -C wallet <target>. Docker must run.

.PHONY: wallet-first-payment wallet-mutation wallet-alone

# The story of the first complete payment with every real part, told in plain lines.
# It fails when the story fails.
wallet-first-payment:
	@out="$$(cd backend && cargo test -q -p payment --test story -- --exact story::the_first_complete_payment --nocapture 2>&1)"; status=$$?; \
	printf '%s\n' "$$out" | sed -n 's/^> //p' | head -n 24; \
	if [ $$status -ne 0 ] || ! printf '%s\n' "$$out" | grep -q "test result: ok. 1 passed"; then \
		printf '%s\n' "$$out" | tail -n 20; exit 1; \
	fi

# Mutation test of one crate, or of those that decide about money (VER-140, QLT-050). It takes
# hours for a crate with a database: once a week and before a release.
#   make -C wallet wallet-mutation CRATE=kit-money
# `guard`, `proofs`, `watch` and the gates belong to the other side of the checks.
MUTATION_CRATES := kit-money kit-request ledger pricing-limits movement identity
CRATE ?= $(MUTATION_CRATES)
wallet-mutation:
	@set -e; for crate in $(CRATE); do \
		case $$crate in pin) least=95;; *) least=85;; esac; \
		case $$crate in kit-request) also=kit-program;; *) also=;; esac; \
		sh scripts/mutation.sh $$crate $$least $$also; \
	done

# Every test of these crates alone, in a process of its own, the last one first (VER-003).
#   make -C wallet wallet-alone CRATE=kit-db
ALONE_CRATES := kit-money kit-ids kit-flow kit-request kit-db kit-events
wallet-alone: CRATE = $(ALONE_CRATES)
wallet-alone:
	@set -e; for crate in $(CRATE); do sh scripts/alone.sh $$crate; done
