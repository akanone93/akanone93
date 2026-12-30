# SPDX-FileCopyrightText: 2026 Plux contributors
# SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

# Targets of the wallet part, run as make -C wallet <target>. Docker must run.

.PHONY: wallet-first-payment

# The story of the first complete payment with every real part, told in plain lines.
# It fails when the story fails.
wallet-first-payment:
	@out="$$(cd backend && cargo test -q -p payment --test story -- --exact story::the_first_complete_payment --nocapture 2>&1)"; status=$$?; \
	printf '%s\n' "$$out" | sed -n 's/^> //p' | head -n 24; \
	if [ $$status -ne 0 ] || ! printf '%s\n' "$$out" | grep -q "test result: ok. 1 passed"; then \
		printf '%s\n' "$$out" | tail -n 20; exit 1; \
	fi
