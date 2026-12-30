# ============================================================================
# mk/stack.mk — the Docker Compose stack, the dev loop and the server image
# ============================================================================
# Included by the Makefile. A change to this file runs the Compose and image
# jobs on a pull request (ci/affected.json, ADR-0043).

.PHONY: docker-check compose-secrets compose-up compose-down test-db test-db-down compose-seed dev dev-starter dev-app compose-test image-check zap-api

##@ Stack (Docker Compose)

COMPOSE_DIR := deploy/compose
COMPOSE     := docker compose -f $(COMPOSE_DIR)/compose.yaml
# The development CA the server's certificate chains to. Go clients on Linux
# read it from SSL_CERT_FILE; elsewhere trust it first (deploy/compose/README.md).
DEV_CA      := $(abspath $(COMPOSE_DIR))/.secrets/tls/ca.crt

compose-secrets: ## Generate the stack's credentials into deploy/compose/.secrets on first run
	@$(COMPOSE_DIR)/init-secrets.sh

# Docker must answer this user before anything is built. A refusal of the
# socket is the usual first-run failure on Linux and WSL; the fix is printed,
# never applied, because the docker group is as powerful as root.
docker-check: ## Check that Docker runs and answers this user
	@out=$$(docker info 2>&1) && exit 0; \
	if printf '%s' "$$out" | grep -qi 'permission denied'; then \
		echo "✗ Docker refused user $$(id -un) (permission denied on its socket). Either:" >&2; \
		echo "    sudo usermod -aG docker $$(id -un)   # then open a new shell; the docker group is equivalent to root" >&2; \
		echo "  or, with Docker Desktop on Windows: Settings > Resources > WSL integration > turn on this distribution," >&2; \
		echo "  then run 'wsl --shutdown' in PowerShell and reopen the terminal." >&2; \
	else \
		echo "✗ Docker does not answer: is it installed and running? ($$(printf '%s' "$$out" | tail -n 1))" >&2; \
	fi; \
	exit 1

compose-up: docker-check compose-secrets studio-image-inputs ## Start the single-node stack: server, function runner and egress, PostgreSQL, SeaweedFS, Valkey, OTel, Prometheus, Grafana; COMPOSE_PROFILES=functions adds the builder, visual-diff the render worker and ai the AI role (DEP-002)
	$(COMPOSE) up -d --build --wait
	@echo "Plux Server: https://localhost:8080  Grafana: http://localhost:3000  Prometheus: http://localhost:9090"

compose-down: ## Stop the stack, the services of every profile included (volumes are kept; add -v by hand to delete them)
	$(COMPOSE) --profile '*' down

test-db: ## Start a throwaway PostgreSQL for the tests and print the PLUX_TEST_DATABASE_URL to export (TEST_DB_PORT=55432)
	@scripts/test-db.sh up

test-db-down: ## Remove the test database and its data
	@scripts/test-db.sh down

# The starter app under `make dev`: where the device reaches the stack
# (after `adb reverse`, localhost works on Android too) and the defines
# file dev-starter writes from the seeded installation.
DEV_ENDPOINT    ?= https://localhost:8080
STARTER_DEFINES := apps/starter/.dart_defines.json
# A connected Android or iOS device, emulator or simulator for the starter.
STARTER_DEVICE  := flutter devices --machine 2>/dev/null | grep -Eq '"targetPlatform": *"(android|ios)'

# `make dev` keeps `adb reverse tcp:$(DEV_ADB_PORT)` applied to every
# Android phone adb sees, plugged in or over wireless debugging, so a phone
# reaches the stack at https://localhost without anyone typing it (ADR-0104).
# DEV_ADB_REVERSE=0 leaves adb alone, for those who run it by hand.
DEV_ADB_REVERSE ?= 1
DEV_ADB_PORT    ?= 8080

# The compose profiles `make dev` adds to any COMPOSE_PROFILES of the caller:
# the render worker, without which a release request's visual diffs, and so a
# publish from Studio, cannot finish (STU-100, O-9). DEV_PROFILES= leaves it out.
DEV_PROFILES ?= visual-diff

# Verifies: DEP-020.
dev: ## Start the stack with hot reload of the server and, with a device or emulator attached, of the starter app, and the render worker of visual diffs; keep adb reverse on for phones (DEV_ADB_REVERSE=0 off); seed sample apps on first run (DEP-020)
	COMPOSE_PROFILES="$$(printf '%s,%s' "$${COMPOSE_PROFILES:-}" "$(DEV_PROFILES)" | sed 's/^,//; s/,$$//')" \
		"$(MAKE)" compose-seed COMPOSE_OVERLAY=$(COMPOSE_DIR)/compose.dev.yaml
	"$(MAKE)" dev-starter
	@adb=; if [ "$(DEV_ADB_REVERSE)" != 0 ]; then scripts/adb-reverse-watch.sh "$(DEV_ADB_PORT)" & adb=$$!; fi; \
	if $(STARTER_DEVICE); then \
		echo "Server: rebuilt on every change under backend/ (log: $(COMPOSE_DIR)/.dev-watch.log)."; \
		$(COMPOSE) -f $(COMPOSE_DIR)/compose.dev.yaml watch --no-up --quiet > $(COMPOSE_DIR)/.dev-watch.log 2>&1 & watch=$$!; \
		trap 'kill $$watch $$adb 2>/dev/null' EXIT INT TERM; \
		"$(MAKE)" --no-print-directory dev-app; \
	else \
		trap 'kill $$adb 2>/dev/null' EXIT INT TERM; \
		echo "No Android or iOS device, emulator or simulator attached: watching the server only."; \
		echo "Start one and run 'make dev-app' in a second terminal for the starter app with hot reload."; \
		$(COMPOSE) -f $(COMPOSE_DIR)/compose.dev.yaml watch --no-up; \
	fi

dev-starter: ## Point the starter app at the seeded dev stack: write its defines and pull its baseline (DEP-020)
	@test -s $(COMPOSE_DIR)/.secrets/dev.env || { echo "✗ no seeded stack: run 'make dev' first"; exit 1; }
	@. ./$(COMPOSE_DIR)/.secrets/dev.env && \
		{ test -n "$$PLUX_DEV_STARTER" || { echo "✗ this stack was seeded before the starter app: delete its volumes (docker compose down -v) and run 'make dev'"; exit 1; }; } && \
		printf '{"PLUX_ENDPOINT":"%s","PLUX_APP_ID":"%s","PLUX_ENVIRONMENT":"staging"}\n' "$(DEV_ENDPOINT)" "$$PLUX_DEV_STARTER" > $(STARTER_DEFINES) && \
		cd backend && PLUX_TOKEN="$$PLUX_DEV_TOKEN" $(GO) run -exec "env SSL_CERT_FILE=$(DEV_CA)" ./cmd/plux pull --server https://localhost:8080 --org "$$PLUX_DEV_ORGANIZATION" \
			--app "$$PLUX_DEV_STARTER" --env staging -o ../apps/starter/assets/plux
	@echo "Starter: $(STARTER_DEFINES) and its baseline in apps/starter/assets/plux"

dev-app: ## Run the starter app against the dev stack with Flutter hot reload: r reloads, R restarts, q quits (DEP-020)
	@test -s $(STARTER_DEFINES) || "$(MAKE)" --no-print-directory dev-starter
	@if command -v adb >/dev/null 2>&1; then adb reverse tcp:8080 tcp:8080 >/dev/null 2>&1 || true; fi
	cd apps/starter && flutter run --dart-define-from-file=.dart_defines.json
# COMPOSE_OVERLAY adds a Compose file for compose-seed (dev or load).
COMPOSE_OVERLAY ?=

compose-seed: docker-check compose-secrets studio-image-inputs ## Start the stack and, on first run, seed an administrator, the loan calculator and the starter app promoted to staging
	$(COMPOSE) $(if $(COMPOSE_OVERLAY),-f $(COMPOSE_OVERLAY)) up -d --build --wait
	@# dev.env belongs to the database it was seeded into. New volumes (a reset
	@# Docker or WSL) keep the file but not the account: its token is then
	@# refused (401), and the stack is seeded again. Any other answer keeps it.
	@# The token reaches curl on its standard input, never in its arguments (ps).
	@if [ -s $(COMPOSE_DIR)/.secrets/dev.env ]; then \
		code=$$(. ./$(COMPOSE_DIR)/.secrets/dev.env && printf 'Authorization: Bearer %s\n' "$$PLUX_DEV_TOKEN" | \
			curl -s -o /dev/null -w '%{http_code}' --cacert "$(DEV_CA)" -H @- -H 'Content-Type: application/json' -d '{}' \
			https://localhost:8080/plux.v1.IdentityService/GetCurrentUser || true); \
		if [ "$$code" = 401 ]; then \
			mv $(COMPOSE_DIR)/.secrets/dev.env $(COMPOSE_DIR)/.secrets/dev.env.stale; \
			echo "! dev.env does not belong to this stack's database (new volumes?): kept as dev.env.stale, seeding again"; \
		fi; \
	fi
	@if [ ! -s $(COMPOSE_DIR)/.secrets/dev.env ]; then \
		umask 077; \
		$(COMPOSE) $(if $(COMPOSE_OVERLAY),-f $(COMPOSE_OVERLAY)) run --rm --no-deps plux-server seed -config /etc/plux/plux.yaml -out - > $(COMPOSE_DIR)/.secrets/dev.env && \
		. ./$(COMPOSE_DIR)/.secrets/dev.env && \
		(cd backend && PLUX_TOKEN="$$PLUX_DEV_SEED_TOKEN" $(GO) run -exec "env SSL_CERT_FILE=$(DEV_CA)" ./cmd/plux publish --server https://localhost:8080 --org "$$PLUX_DEV_ORGANIZATION" \
			--app "$$PLUX_DEV_APP" -C ../schema/testdata/documents/loan-calculator --promote staging && \
		 PLUX_TOKEN="$$PLUX_DEV_SEED_TOKEN" $(GO) run -exec "env SSL_CERT_FILE=$(DEV_CA)" ./cmd/plux publish --server https://localhost:8080 --org "$$PLUX_DEV_ORGANIZATION" \
			--app "$$PLUX_DEV_STARTER" -C ../schema/testdata/documents/starter --env staging --promote staging); \
		seeded=$$?; \
		sed -i '/^PLUX_DEV_SEED_TOKEN=/d' $(COMPOSE_DIR)/.secrets/dev.env; \
		if [ $$seeded -ne 0 ]; then \
			echo "✗ seeding failed (see above); fix it, then: rm $(COMPOSE_DIR)/.secrets/dev.env and run make dev again"; \
			rm -f $(COMPOSE_DIR)/.secrets/dev.env; exit 1; \
		fi; \
		echo "Seeded dev@plux.localhost; password and token in $(COMPOSE_DIR)/.secrets/dev.env"; \
	fi

# Verifies: QA-005.
compose-test: compose-secrets ## Run the Go integration and end-to-end tests against the stack's PostgreSQL, SeaweedFS and Valkey (QA-005)
	$(COMPOSE) -f $(COMPOSE_DIR)/compose.test.yaml up -d --wait postgres seaweedfs valkey
	@# The bucket job runs to its end here: `up --wait` fails on a named service that has exited, even with status 0.
	$(COMPOSE) -f $(COMPOSE_DIR)/compose.test.yaml run --rm s3-bucket
	. ./$(COMPOSE_DIR)/.secrets/postgres.env && . ./$(COMPOSE_DIR)/.secrets/plux-server.env && cd backend && \
		PLUX_TEST_DATABASE_URL="postgres://plux:$$PLUX_APP_PASSWORD@127.0.0.1:55432/plux?sslmode=disable" \
		PLUX_TEST_S3_ENDPOINT=http://127.0.0.1:58333 PLUX_TEST_S3_BUCKET=plux \
		PLUX_TEST_S3_ACCESS_KEY_ID="$$PLUX_OBJECT_STORAGE_ACCESS_KEY_ID" \
		PLUX_TEST_S3_SECRET_ACCESS_KEY="$$PLUX_OBJECT_STORAGE_SECRET_ACCESS_KEY" \
		PLUX_TEST_VALKEY_URL=redis://127.0.0.1:56379 \
		$(GO) test -race -count=1 ./internal/storage/... ./internal/cache/... ./internal/server/... ./internal/api/... ./internal/release/...

# The image as shipped, for this machine's platform: its plux-svgc and
# Skia library must reproduce the golden output (CI runs it on amd64 and
# arm64, CMP-002), and every component must carry its notices.
IMAGE_CHECK_TAG ?= plux-server:check
# Verifies: CMP-031, CMP-002.
image-check: ## Build the server image and check its SVG compiler's output and its third-party notices
	docker build -f backend/Dockerfile --target server -t $(IMAGE_CHECK_TAG) .
	@out=$$(mktemp); trap 'rm -f "$$out"' EXIT; \
	docker run --rm -i --network none --entrypoint /usr/local/bin/plux-svgc $(IMAGE_CHECK_TAG) \
		--libpathops /usr/local/lib/plux/libpath_ops.so < packages/plux_svgc/test/icon.svg > "$$out"; \
	cmp "$$out" packages/plux_svgc/test/icon.pathops.vec && echo "✓ plux-svgc in the image reproduces the golden"
	@id=$$(docker create $(IMAGE_CHECK_TAG)); trap 'docker rm -f "$$id" >/dev/null' EXIT; \
	docs=$$(docker cp "$$id:/usr/share/doc" - | tar -t); \
	for f in plux-server/go.LICENSE plux-server/THIRD_PARTY_NOTICES.txt plux-server/LICENSE-material-design-icons \
		plux-server/LICENSE-cupertino-icons plux-svgc/dart-sdk.LICENSE plux-svgc/skia.LICENSE plux-svgc/flutter-path_ops.LICENSE; do \
		printf '%s\n' "$$docs" | grep -qx "doc/$$f" || { echo "✗ the image lacks /usr/share/doc/$$f" >&2; exit 1; }; \
	done; echo "✓ the image carries its third-party notices"

# The OWASP ZAP baseline scan of the API (QA-008; Studio's is P11). The
# official image is pinned by digest like the stack's own images: the
# multi-arch index of `ghcr.io/zaproxy/zaproxy:stable` on 2026-10-11.
ZAP_IMAGE  := ghcr.io/zaproxy/zaproxy:stable@sha256:7aaa659b0d43078febd82e29bad112285c370727e86ab8340444220e17d9f0d2
ZAP_TARGET ?= https://localhost:8080
ZAP_OUT    := $(abspath build/zap)
# Extra ZAP command line options (zap-baseline.py -z), for example to trust
# the stack's development CA when the image does not.
ZAP_OPTS   ?=

# Verifies: QA-008.
zap-api: ## Scan the running Compose stack's API with the ZAP baseline, ignoring only test/zap/api-rules.tsv; report in build/zap (QA-008)
	@# compose up --wait returns once the server's container runs, not once it answers: wait, at most two minutes.
	@for i in $$(seq 60); do \
		curl -fsS --cacert $(DEV_CA) $(ZAP_TARGET)/readyz >/dev/null 2>&1 && break; \
		[ "$$i" = 60 ] && { echo "✗ no stack answering at $(ZAP_TARGET): run 'make compose-up' first"; exit 1; }; \
		sleep 2; \
	done
	@mkdir -p $(ZAP_OUT) && chmod a+w $(ZAP_OUT) && cp test/zap/api-rules.tsv $(ZAP_OUT)/api-rules.tsv
	@# The container shares the host's network to reach the stack's loopback port. Exit 0 is a clean scan; 1 a failed rule, 2 a warning, 3 an error: all but 0 fail.
	docker run --rm --network host -v $(ZAP_OUT):/zap/wrk:rw $(ZAP_IMAGE) \
		zap-baseline.py -t $(ZAP_TARGET) -c api-rules.tsv -r zap-api.html -J zap-api.json -w zap-api.md $(if $(ZAP_OPTS),-z "$(ZAP_OPTS)")
