# SPDX-FileCopyrightText: 2026 Plux contributors
# SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

# Protocol Buffers of the wallet system: generation, lint and the check for
# breaking changes (ARC-007, ARC-008, ARC-034). Runs from the repository root.

WALLET_BUF_VERSION     ?= 1.73.0
WALLET_BUFFA_VERSION   ?= 0.9.2
WALLET_CONNECT_VERSION ?= 0.10.0

BUF ?= buf

WALLET_PROTO       := wallet/proto
WALLET_PROTO_CRATE := wallet/backend/kit/proto
WALLET_PROTO_BASE  ?= origin/plux3_cld
WALLET_PLUGINS     := $(or $(XDG_CACHE_HOME),$(HOME)/.cache)/wallet/proto-tools/buffa-$(WALLET_BUFFA_VERSION)-connect-$(WALLET_CONNECT_VERSION)
WALLET_PROTO_FRESH := $(CURDIR)/wallet/backend/target/proto-check

WALLET_CARGO_INSTALL = CARGO_BUILD_JOBS=2 nice -n 10 cargo install --locked --quiet --root "$(WALLET_PLUGINS)"

# Each input folder and the folder under the crate that holds its code.
WALLET_PROTO_SETS := $(WALLET_PROTO):src/gen \
	$(WALLET_PROTO_CRATE)/testdata/service:tests/gen/service \
	$(WALLET_PROTO_CRATE)/testdata/compat-before:tests/gen/before \
	$(WALLET_PROTO_CRATE)/testdata/compat-after:tests/gen/after

# Of the main set only the shared definitions become code. The crates of the
# modules have plain types of their own (docs/interfaces-howto.md), and what
# carries the calls between programs is decided with step W0-06.2: this
# generator writes about 700 lines for each message.
WALLET_PROTO_SHARED := --path $(WALLET_PROTO)/wallet/v1/types.proto --path $(WALLET_PROTO)/wallet/v1/options.proto

.PHONY: wallet-gen wallet-gen-check wallet-proto-lint wallet-proto-breaking wallet-proto-tools

$(WALLET_PLUGINS)/.installed:
	$(WALLET_CARGO_INSTALL) --version =$(WALLET_BUFFA_VERSION) protoc-gen-buffa
	$(WALLET_CARGO_INSTALL) --version =$(WALLET_BUFFA_VERSION) protoc-gen-buffa-packaging
	$(WALLET_CARGO_INSTALL) --version =$(WALLET_CONNECT_VERSION) connectrpc-codegen
	@touch $@

wallet-proto-tools: $(WALLET_PLUGINS)/.installed ## Install the pinned wallet code generators
	@got="$$("$(BUF)" --version)"; [ "$$got" = "$(WALLET_BUF_VERSION)" ] || \
		{ echo "buf $(WALLET_BUF_VERSION) is required, found '$$got'" >&2; exit 1; }

# The sed drops the blank lines that the packaging plugin leaves at the end of
# an empty tree; the repository hooks refuse them.
# $(call wallet_generate,<folder that receives the folders named in the sets>)
define wallet_generate
	set -e; for set in $(WALLET_PROTO_SETS); do \
		only=; [ "$${set%%:*}" != "$(WALLET_PROTO)" ] || only="$(WALLET_PROTO_SHARED)"; \
		PATH="$(WALLET_PLUGINS)/bin:$$PATH" "$(BUF)" generate "$${set%%:*}" $$only \
			--template $(WALLET_PROTO)/buf.gen.yaml -o "$(1)/$${set#*:}"; \
		find "$(1)/$${set#*:}" -name '*.rs' -exec sed -i -e :a -e '/^\n*$$/{$$d;N;ba' -e '}' {} +; \
	done
endef

wallet-gen: wallet-proto-tools ## Regenerate the wallet code from the .proto files
	$(call wallet_generate,$(WALLET_PROTO_CRATE))

# The fresh copy stays under target/; the generator empties it on every run.
wallet-gen-check: wallet-proto-tools ## Fail if the committed wallet code differs from a fresh generation
	@$(call wallet_generate,$(WALLET_PROTO_FRESH)); \
	for set in $(WALLET_PROTO_SETS); do out="$${set#*:}"; \
		diff -r "$(WALLET_PROTO_FRESH)/$$out" "$(WALLET_PROTO_CRATE)/$$out" || \
			{ echo "generated code in $(WALLET_PROTO_CRATE)/$$out differs; run 'make wallet-gen'" >&2; exit 1; }; \
	done

wallet-proto-lint: ## Lint and format check of the wallet .proto files
	"$(BUF)" lint $(WALLET_PROTO)
	"$(BUF)" format --diff --exit-code $(WALLET_PROTO)

# Until the file wallet/proto/RELEASED exists a breaking change is reported
# and does not fail (ARC-034: after the first release).
wallet-proto-breaking: ## Compare the wallet interfaces with the merge base
	@set -e; base="$$(git merge-base HEAD $(WALLET_PROTO_BASE))"; \
	if ! git cat-file -e "$$base:$(WALLET_PROTO)/buf.yaml" 2>/dev/null; then \
		echo "no wallet interfaces at the merge base $$base; nothing to compare"; exit 0; fi; \
	if "$(BUF)" breaking $(WALLET_PROTO) \
		--against "$$(git rev-parse --path-format=absolute --git-common-dir)#ref=$$base,subdir=$(WALLET_PROTO)"; then \
		echo "no breaking change against $$base"; \
	elif [ -e $(WALLET_PROTO)/RELEASED ]; then exit 1; \
	else echo "reported only: nothing is released yet"; fi
