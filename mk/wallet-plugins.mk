# SPDX-FileCopyrightText: 2026 Plux contributors
# SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

# ============================================================================
# mk/wallet-plugins.mk — gates of the wallet system's service plugins
# ============================================================================
# PLUX=<path> names another build of the platform's tool. WALLET_ENV=live
# refuses a plugin that waits for a function of the platform. REUSE.toml lists
# wallet paths and not this fragment, so its header states the licence itself.

.PHONY: wallet-plugins-check wallet-plugins-build

PLUX          ?= plux
WALLET_ENV    ?= test
WALLET_PLUGOUT ?= $(CURDIR)/wallet/backend/target/plugins

##@ Wallet system

wallet-plugins-check: ## Check the service plugins with the platform's tool and the wallet rules (PLT-030)
	cd wallet/scripts/plugins && python3 -B -m unittest -q
	python3 -B wallet/scripts/plugins/make/run.py --compare wallet/plugins
	python3 -B wallet/scripts/plugins/check.py wallet/plugins --tool "$(PLUX)"

wallet-plugins-build: ## Build the service plugins; WALLET_ENV=live refuses waiting functions
	@case "$(WALLET_ENV)" in test|live) ;; *) echo "✗ WALLET_ENV is test or live" >&2; exit 1 ;; esac
	python3 -B wallet/scripts/plugins/check.py wallet/plugins --tool "$(PLUX)" $(if $(filter live,$(WALLET_ENV)),--live)
	"$(PLUX)" build -o "$(WALLET_PLUGOUT)/$(WALLET_ENV)" wallet/plugins
