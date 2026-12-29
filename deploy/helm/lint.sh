#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Plux contributors
# SPDX-License-Identifier: Apache-2.0

# `make helm-lint` (DEP-003, DEP-004): lints the chart, renders it for every
# values file under plux/ci/, validates the output against the Kubernetes and
# CloudNativePG schemas, and checks the properties the chart promises (the
# values schema is strict, Pod Security "restricted", L-4). Needs helm and
# kubeconform (make install-helm-tools).
set -euo pipefail

HELM=${HELM:-helm}
KUBECONFORM=${KUBECONFORM:-kubeconform}
KUBE_VERSION=${KUBE_VERSION:-1.34.0}
# Schemas of the custom resources the chart renders (the CloudNativePG Cluster).
CRD_SCHEMAS='https://raw.githubusercontent.com/datreeio/CRDs-catalog/main/{{.Group}}/{{.ResourceKind}}_{{.ResourceAPIVersion}}.json'

here=$(cd "$(dirname "$0")" && pwd)
chart=$here/plux
out=$(mktemp -d)
trap 'rm -rf "$out"' EXIT

fail() { echo "✗ $*" >&2; exit 1; }

render() { "$HELM" template plux "$chart" --namespace plux --kube-version "$KUBE_VERSION" "$@"; }

shopt -s nullglob
values=("$chart"/ci/*-values.yaml)
[ "${#values[@]}" -gt 0 ] || fail "no values files under $chart/ci"

for f in "${values[@]}"; do
	name=$(basename "$f" -values.yaml)
	echo "── $name"
	"$HELM" lint --strict "$chart" -f "$f" >/dev/null || { "$HELM" lint --strict "$chart" -f "$f"; fail "helm lint $name"; }
	render -f "$f" >"$out/$name.yaml"
	"$KUBECONFORM" -kubernetes-version "$KUBE_VERSION" -strict -summary \
		-schema-location default -schema-location "$CRD_SCHEMAS" <"$out/$name.yaml"
done

echo "── values schema"
# The schema is strict: a misspelt key or a value of the wrong kind is an error.
for bad in foo=1 api.replicsa=2 postgresql.mode=mysql signing.backend=hsm valkey.sentinel.replicas=2 server.publicBaseURL=http://plux.example.com; do
	if "$HELM" lint "$chart" -f "$chart/ci/default-values.yaml" --set "$bad" >/dev/null 2>&1; then
		fail "values.schema.json accepted $bad"
	fi
done
# Required settings are named in the error, not left to a panic.
for missing in "server.publicBaseURL=" "signing.vault.address="; do
	if render -f "$chart/ci/default-values.yaml" --set "$missing" >/dev/null 2>&1; then
		fail "the chart rendered without ${missing%=}"
	fi
done

echo "── properties"
ha=$out/ha.yaml
# Pod Security "restricted": every workload runs as non-root, and nothing
# weakens the container.
workloads=$(grep -Ec '^kind: (Deployment|StatefulSet|Job|CronJob|Pod)$' "$ha")
nonroot=$(grep -c 'runAsNonRoot: true' "$ha")
[ "$workloads" -eq "$nonroot" ] || fail "$workloads workloads but $nonroot pods with runAsNonRoot"
if grep -En 'privileged: true|runAsUser: 0$|allowPrivilegeEscalation: true|hostNetwork|hostPID|hostIPC|hostPath|readOnlyRootFilesystem: false|^ +add:|type: Unconfined|automountServiceAccountToken: true' "$ha"; then
	fail "a workload weakens Pod Security restricted"
fi
# L-4: the roles that run tenant code hold no credential, keys or token.
funcs=$(render -f "$chart/ci/ha-values.yaml" --show-only templates/functions.yaml)
# An unmasked /proc is the builder's alone, and only in a user namespace of
# its own (ADR-0106).
[ "$(grep -c 'procMount: Unmasked' "$ha")" -eq 1 ] || fail "procMount: Unmasked is set on a workload other than the builder"
grep -q 'procMount: Unmasked' <<<"$funcs" && grep -q 'hostUsers: false' <<<"$funcs" ||
	fail "the builder's /proc is unmasked without a user namespace of its own (hostUsers: false)"
if grep -En 'secretKeyRef|valueFrom|PLUX_|postgres-ca|name: keys|name: trust|projected' <<<"$funcs"; then
	fail "fnrunner, egress or builder holds a data credential (L-4)"
fi
# The render worker holds no credential either, keeps its root file system
# read-only, is reached by the worker role alone and reaches nothing.
render=$(render -f "$chart/ci/ha-values.yaml" --show-only templates/render-worker.yaml)
if grep -En 'secretKeyRef|valueFrom|PLUX_|postgres-ca|name: keys|name: trust|projected|readOnlyRootFilesystem: false' <<<"$render"; then
	fail "the render worker holds a data credential or a writable root file system (L-4)"
fi
grep -q 'kind: Deployment' <<<"$render" || fail "the render worker is not rendered where renderWorker.enabled is true"
grep -Eq 'renderWorker:' <<<"$(render -f "$chart/ci/ha-values.yaml" --show-only templates/configmap.yaml)" || fail "the worker's configuration has no renderWorker.address"
np=$(render -f "$chart/ci/ha-values.yaml" --show-only templates/networkpolicy.yaml | awk '/name: plux-render-worker$/ {on = 1} on && /^---/ {exit} on')
grep -q 'egress: \[\]' <<<"$np" || fail "the render worker's NetworkPolicy lets it reach something"
if grep -Eq 'name: plux-render-worker|component: render-worker$' "$out/default.yaml"; then
	fail "the render worker is rendered although renderWorker.enabled is false"
fi
# The ai role (ADR-0134): off by default; it signs nothing and gets no
# object-store key; its NetworkPolicy leads to the egress role and the data
# stores and never to the internet; the egress role knows it by its name.
if grep -Eq 'component: ai$|^ +roles: \[ai\]|- ai$|privateHosts' "$out/default.yaml"; then
	fail "the ai role is rendered although ai.enabled is false"
fi
ai=$(render -f "$chart/ci/ha-values.yaml" --show-only templates/ai.yaml)
grep -q 'kind: Deployment' <<<"$ai" || fail "the ai role is not rendered where ai.enabled is true"
if grep -En 'PLUX_OBJECT_STORAGE|containerPort' <<<"$ai"; then
	fail "the ai role holds an object-store key or opens a listener"
fi
grep -q 'name: plux-vault-ai$' <<<"$ai" || fail "the ai role does not use its own Vault token (ai.vaultTokenSecret)"
np=$(awk '/^  name: plux-ai-egress$/ {on = 1} on && /^---/ {exit} on' "$ha")
grep -q 'component: egress' <<<"$np" || fail "the ai role's NetworkPolicy does not lead to the egress role"
if grep -q 'cidr: 0.0.0.0/0' <<<"$np"; then
	fail "the ai role's NetworkPolicy leads to the internet"
fi
aiOnly=$(render -f "$chart/ci/default-values.yaml" --set ai.enabled=true)
grep -Pzq 'roles:\n +- egress\n' <<<"$aiOnly" || fail "the ai role is rendered without the egress role"
[ "$(grep -c 'clientName: plux-ai$' <<<"$aiOnly")" -eq 3 ] || fail "the api, ai and egress roles do not agree on the ai role's name"
if grep -q 'component: fnrunner' <<<"$aiOnly"; then
	fail "the ai role renders the function runner"
fi
if "$HELM" lint "$chart" -f "$chart/ci/default-values.yaml" --set 'ai.privateHosts={http://ollama:11434}' >/dev/null 2>&1; then
	fail "values.schema.json accepted an ai.privateHosts that is not a host and port"
fi
# The seccomp profile is the builder's alone.
[ "$(grep -c 'type: Localhost' "$ha")" -eq 1 ] || fail "only the builder uses a Localhost seccomp profile"
# No credential is set inline: a variable that carries one is a reference.
if ! render -f "$chart/ci/ha-values.yaml" | awk '/name: PLUX_[A-Z_]*(TOKEN|PASSWORD|SECRET)/ {getline; if ($1 == "value:") bad = 1} END {exit bad}'; then
	fail "a credential is set inline"
fi

echo "── backups (DEP-010)"
# Backups archive the WAL at least every archive_timeout and take base backups
# on a schedule; the marker holds no inline credential.
for f in ha backup; do
	grep -q '^kind: ScheduledBackup$' "$out/$f.yaml" || fail "$f: no ScheduledBackup"
	grep -q 'barmanObjectStore:' "$out/$f.yaml" || fail "$f: the Cluster has no object store"
	grep -Eq '^ +archive_timeout: ' "$out/$f.yaml" || fail "$f: the Cluster sets no archive_timeout"
	grep -q 'component: backup-marker' "$out/$f.yaml" || fail "$f: no consistency marker"
done
if ! awk '/name: AWS_(ACCESS_KEY_ID|SECRET_ACCESS_KEY)/ {getline; if ($1 == "value:") bad = 1} END {exit bad}' "$out/ha.yaml"; then
	fail "the consistency marker holds an inline credential"
fi
# Off, the chart renders no backup resource: no ScheduledBackup, no archive.
if grep -Eq '^kind: ScheduledBackup$|barmanObjectStore:|component: backup-marker' "$out/default.yaml"; then
	fail "backups are rendered although postgresql.cnpg.backup.enabled is false"
fi
# A restore creates the cluster from the store, to the target, and archives nowhere.
grep -q '^    recovery:$' "$out/restore.yaml" || fail "restore: the Cluster has no recovery bootstrap"
grep -q 'targetLSN: 0/5000060' "$out/restore.yaml" || fail "restore: the recovery target is missing"
if grep -Eq '^kind: ScheduledBackup$|^ +archive_timeout: ' "$out/restore.yaml"; then
	fail "a restored cluster archives into the store it was restored from"
fi
# A cluster cannot archive into the folder it restores from.
if render -f "$chart/ci/restore-values.yaml" --set postgresql.cnpg.backup.enabled=true >/dev/null 2>&1; then
	fail "the chart rendered a restore that archives into its own source"
fi
# An archive timeout above five minutes would break the RPO; the schema refuses it.
if "$HELM" lint "$chart" -f "$chart/ci/backup-values.yaml" --set postgresql.cnpg.backup.archiveTimeout=10m >/dev/null 2>&1; then
	fail "values.schema.json accepted an archiveTimeout above five minutes"
fi

echo "── dev sessions (DEV-002)"
# The api ingress routes the WebSocket upgrade path and, on nginx, holds an idle
# upgraded connection longer than devSession.idleTimeout (120 s by default).
ing=$(render -f "$chart/ci/ha-values.yaml" --show-only templates/api.yaml)
grep -q 'path: /dev/socket' <<<"$ing" || fail "the api ingress does not route /dev/socket"
grep -q 'nginx.ingress.kubernetes.io/proxy-read-timeout: "150"' <<<"$ing" || fail "the ingress read timeout is not idleTimeout (120s) plus 30 s"
grep -q 'nginx.ingress.kubernetes.io/proxy-send-timeout: "150"' <<<"$ing" || fail "the ingress send timeout is not idleTimeout (120s) plus 30 s"
ing=$(render -f "$chart/ci/ha-values.yaml" --set devSession.idleTimeout=10m --show-only templates/api.yaml)
grep -q 'proxy-read-timeout: "630"' <<<"$ing" || fail "the ingress read timeout does not follow devSession.idleTimeout"
# The server's devSession section comes from the values.
cfg=$(render -f "$chart/ci/ha-values.yaml" --set devSession.pingInterval=20s --set 'devSession.enabledEnvironments={development,staging}' --show-only templates/configmap.yaml)
grep -Pzq 'devSession:\n +enabledEnvironments:\n +- development\n +- staging\n' <<<"$cfg" || fail "devSession.enabledEnvironments is not in the api configuration"
grep -q 'idleTimeout: 120s' <<<"$cfg" || fail "devSession.idleTimeout is not in the api configuration"
grep -q 'pingInterval: 20s' <<<"$cfg" || fail "devSession.pingInterval is not in the api configuration"
# Disabled, the ingress carries neither the path nor the timeouts; a bad duration is refused.
ing=$(render -f "$chart/ci/ha-values.yaml" --set 'devSession.enabledEnvironments=null' --show-only templates/api.yaml)
if grep -Eq '/dev/socket|proxy-read-timeout' <<<"$ing"; then
	fail "the ingress routes /dev/socket although dev sessions are disabled"
fi
if "$HELM" lint "$chart" -f "$chart/ci/default-values.yaml" --set devSession.idleTimeout=soon >/dev/null 2>&1; then
	fail "values.schema.json accepted a devSession.idleTimeout that is not a duration"
fi

echo "── ussd role (DEP-061, DEP-062, DEP-063, DEP-064)"
u=$out/ussd.yaml
# Off, nothing of the role is rendered.
if grep -v '^ *#' "$out/default.yaml" | grep -Eq 'plux-ussd|plux_ussd|component: ussd$'; then
	fail "the ussd role is rendered although ussd.enabled is false"
fi
role=$(render -f "$chart/ci/ussd-values.yaml" --show-only templates/ussd.yaml)
for kind in ServiceAccount Deployment Service PodDisruptionBudget HorizontalPodAutoscaler Ingress; do
	grep -q "^kind: $kind$" <<<"$role" || fail "ussd: no $kind of its own"
done
grep -q 'serviceAccountName: plux-ussd$' <<<"$role" || fail "ussd: the pods use another ServiceAccount"
grep -q 'path: /ussd/v1/gateways$' <<<"$role" || fail "ussd: the ingress routes more than the callbacks"
# L-8, DEP-063: no credential of another role, and its own database user.
if grep -En 'PLUX_DATABASE_URL|PLUX_OBJECT_STORAGE|PLUX_LICENSE|claimName|kind: PersistentVolumeClaim' <<<"$role"; then
	fail "the ussd role holds a data credential of another role (L-8)"
fi
grep -q 'postgres://plux_ussd:' <<<"$role" || fail "ussd: the database URL does not name plux_ussd"
grep -q 'name: plux-ussd-vault' <<<"$role" || fail "ussd: the role's own Vault token is not used"
grep -Pzq 'managed:\n +roles:\n' "$u" || fail "ussd: CloudNativePG manages no role plux_ussd"
grep -q 'CREATE ROLE plux_ussd LOGIN' "$u" || fail "ussd: the role is not created before the first migration"
# DEP-062: in from the ingress controller; out to what is listed.
np=$(render -f "$chart/ci/ussd-values.yaml" --show-only templates/networkpolicy.yaml | awk '/name: plux-ussd$/ {on = 1} on && /^---/ {exit} on')
for want in 'ingress-nginx' 'port: 8447' 'component: postgresql' 'component: valkey' 'component: api' 'component: fnrunner' 'cidr: "196.188.0.10/32"' 'port: 2775'; do
	grep -q "$want" <<<"$np" || fail "ussd: the NetworkPolicy lacks $want"
done
if grep -Eq 'cidr: "?0\.0\.0\.0/0|component: (worker|builder|egress|seaweedfs)$' <<<"$np"; then
	fail "ussd: the NetworkPolicy lets the role reach more than DEP-062 allows"
fi
# Verifies: DEP-062. The egress names these peers and the configured SMPP
# hosts, and no other; no rule is open to everyone.
egress=$(awk '/^  egress:/ {on = 1} on' <<<"$np")
peers=$(grep -o 'component: [a-z-]*$' <<<"$egress" | awk '{print $2}' | sort | paste -sd, -)
[ "$peers" = "api,fnrunner,postgresql,valkey" ] || fail "ussd: the role's egress peers are $peers"
[ "$(grep -o 'cidr: .*' <<<"$egress")" = 'cidr: "196.188.0.10/32"}' ] || fail "ussd: the egress addresses are not the configured SMPP hosts"
[ "$(grep -c '^    - ' <<<"$egress")" -eq 5 ] || fail "ussd: the egress has another number of rules than its peers and SMPP hosts"
if render -f "$chart/ci/ussd-values.yaml" --set ussd.smpp=null --show-only templates/networkpolicy.yaml |
	awk '/name: plux-ussd$/ {on = 1} on && /^---/ {exit} on' | grep -q 'ipBlock'; then
	fail "ussd: an outbound address is allowed without a configured SMPP host"
fi
# Verifies: DEP-064. With Vault or PKCS#11 the runtime's keys are in no
# Secret: the role mounts no key volume, and no Secret holds a runtime key.
for backend in vault pkcs11; do
	r=$(render -f "$chart/ci/ussd-values.yaml" --set "ussd.config.signing.backend=$backend")
	d=$(render -f "$chart/ci/ussd-values.yaml" --set "ussd.config.signing.backend=$backend" --show-only templates/ussd.yaml)
	grep -q "backend: \"\?$backend" <<<"$(render -f "$chart/ci/ussd-values.yaml" --set "ussd.config.signing.backend=$backend" --show-only templates/configmap.yaml)" ||
		fail "ussd: the role is not configured for $backend"
	if grep -Eq 'name: keys$|/var/lib/plux/keys' <<<"$d"; then
		fail "ussd: the role has a key volume with $backend"
	fi
	if awk '/^---/ {s = 0} /^kind: Secret$/ {s = 1} s' <<<"$r" | grep -Eiq 'plux-runtime|runtime[-_.]?(proof|agreement)'; then
		fail "ussd: a Secret holds a runtime key with $backend"
	fi
done
# Production refuses a plaintext listener; an external database needs its URL.
if render -f "$chart/ci/ussd-values.yaml" --set ussd.tls.existingSecret= >/dev/null 2>&1; then
	fail "the chart rendered a production ussd role without TLS"
fi
if render -f "$chart/ci/external-values.yaml" --set ussd.enabled=true --set ussd.tls.existingSecret=t >/dev/null 2>&1; then
	fail "the chart rendered the ussd role without a database URL of its own"
fi
ext=$(render -f "$chart/ci/external-values.yaml" --set ussd.enabled=true --set ussd.tls.existingSecret=t --set ussd.database.existingSecret=plux-ussd-database)
grep -q 'name: plux-ussd-database' <<<"$ext" || fail "ussd: the external database URL is not referenced"

echo "✓ chart: ${#values[@]} values files rendered and validated"
