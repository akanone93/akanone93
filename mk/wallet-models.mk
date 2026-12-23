# SPDX-FileCopyrightText: 2026 Plux contributors
# SPDX-License-Identifier: Apache-2.0

# ============================================================================
# mk/wallet-models.mk — formal models of the wallet system (wallet/models)
# ============================================================================
# Needs Java and the checker: make -f mk/wallet-models.mk wallet-models \
#   TLA_JAR=<path of tla2tools.jar>. Version and hash: wallet/models/README.md.
# The work files of the checker stay in a new temporary folder, which is named
# at the end; the target deletes nothing.

.PHONY: wallet-models

TLA_JAR    ?=
TLA_SHA256 := 936a262061c914694dfd669a543be24573c45d5aa0ff20a8b96b23d01e050e88
TLA_RUN    := nice -n 15 java -Xmx2g -XX:+UseParallelGC

##@ Wallet system

# <Module>.cfg must pass. <Module>_wrong_*.cfg and <Module>_open_*.cfg must be
# refused with exactly the message in their line "REFUSED WITH". <Module>_large.cfg
# is not run here.
wallet-models: ## Check the formal models; deliberate mistakes must be refused (VER-044)
	@[ -f "$(TLA_JAR)" ] || { echo "✗ set TLA_JAR to the path of tla2tools.jar" >&2; exit 1; }
	@echo "$(TLA_SHA256)  $(TLA_JAR)" | sha256sum -c --quiet
	@work=$$(mktemp -d) || exit 1; bad=0; ran=0; \
	for spec in wallet/models/*/*.tla; do \
		dir=$$(dirname "$$spec"); mod=$$(basename "$$spec" .tla); \
		for cfg in "$$dir/$$mod.cfg" "$$dir/$${mod}"_wrong_*.cfg "$$dir/$${mod}"_open_*.cfg; do \
			[ -f "$$cfg" ] || continue; \
			name=$$(basename "$$cfg" .cfg); log="$$work/$$name.log"; ran=$$((ran + 1)); \
			code=0; (cd "$$dir" && $(TLA_RUN) -cp "$(abspath $(TLA_JAR))" tlc2.TLC -workers 2 \
				-lncheck final -metadir "$$work/$$name" -config "$$name.cfg" "$$mod.tla") \
				>"$$log" 2>&1 || code=$$?; \
			want=$$(sed -n 's/^\\\* REFUSED WITH: //p' "$$cfg"); \
			states=$$(sed -n 's/^\([0-9]* states generated, [0-9]* distinct states found\).*/\1/p' "$$log" | tail -1); \
			if [ "$$name" = "$$mod" ]; then \
				if [ "$$code" = 0 ] && grep -q '^Model checking completed. No error' "$$log"; \
				then echo "✓ $$name holds: $$states"; \
				else echo "✗ $$name does not hold"; grep '^Error' "$$log"; bad=1; fi; \
			elif [ -n "$$want" ] && [ "$$code" != 0 ] && grep -qF "Error: $$want" "$$log"; \
			then echo "✓ $$name refused: $$want ($$states)"; \
			else echo "✗ $$name was not refused as stated: $$want"; grep '^Error' "$$log"; bad=1; fi; \
		done; \
	done; \
	echo "work files: $$work"; \
	[ "$$ran" -gt 0 ] || { echo "✗ no model was run" >&2; exit 1; }; exit $$bad
