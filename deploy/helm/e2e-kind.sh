#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Plux contributors
# SPDX-License-Identifier: Apache-2.0

# `make e2e-kind` (DEP-003, DEP-004): installs the chart on a throwaway kind
# cluster with its dependencies and checks it:
#
#   1. the CloudNativePG operator at the pinned release, its manifest verified
#      against a pinned SHA-256 before it is applied;
#   2. the chart with ci/kind-values.yaml and the locally built server image:
#      three PostgreSQL instances, Valkey with Sentinel, SeaweedFS, the api,
#      worker, fnrunner and egress roles (two replicas each);
#   3. `helm test` (the api answers ready and refuses an unauthenticated
#      manifest request);
#   4. the ussd role (ci/kind-ussd-values.yaml): it starts, asks for its
#      enrolment, is not ready before it, is enrolled through the API as an
#      administrator does, and then answers; from here on `helm test` covers it;
#   5. a rolling upgrade, whose pre-upgrade hook migrates the database, then
#      `helm test` again;
#   6. failover: the Valkey master and the PostgreSQL primary are deleted, the
#      installation recovers and `helm test` passes again.
#
# Needs Docker, kind, helm, kubectl, openssl and Go (for the CLI). The cluster is deleted at the end;
# E2E_KEEP=1 keeps it.
set -Eeuo pipefail
# The failing line and command, printed last so a CI log shows it first.
trap 'failed_at="line $LINENO: $BASH_COMMAND"' ERR

HELM=${HELM:-helm}
KIND=${KIND:-kind}
KUBECTL=${KUBECTL:-kubectl}
GO=${GO:-go}
CLUSTER=${E2E_CLUSTER:-plux-e2e}
NAMESPACE=plux
IMAGE=${E2E_IMAGE:-plux-server:e2e}
CNPG_VERSION=${CNPG_VERSION:?set CNPG_VERSION}
CNPG_SHA256=${CNPG_SHA256:?set CNPG_SHA256}

here=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$here/../.." && pwd)
chart=$here/plux
work=$(mktemp -d)
pids=()

fail() { echo "✗ $*" >&2; exit 1; }

for tool in docker "$KIND" "$HELM" "$KUBECTL" "$GO" openssl curl sha256sum; do
	command -v "$tool" >/dev/null || fail "$tool is required"
done
docker info >/dev/null 2>&1 || fail "the Docker daemon is not running"

diagnostics() {
	echo "── diagnostics" >&2
	# Why pods are not running: the warning events and the description of
	# every pod that is neither running nor finished, in every namespace.
	echo "── warning events" >&2
	"$KUBECTL" get events -A --field-selector type=Warning --sort-by=.lastTimestamp 2>/dev/null | tail -n 40 >&2 || true
	"$KUBECTL" get pods -A --field-selector=status.phase!=Running,status.phase!=Succeeded \
		-o custom-columns=NS:.metadata.namespace,NAME:.metadata.name --no-headers 2>/dev/null |
		while read -r ns name; do
			echo "── describe $ns/$name" >&2
			"$KUBECTL" --namespace "$ns" describe pod "$name" 2>/dev/null | sed -n '/^Events:/,$p' >&2 || true
		done
	"$KUBECTL" get pods,pvc,cluster.postgresql.cnpg.io -A -o wide >&2 || true
	"$KUBECTL" --namespace "$NAMESPACE" describe pods >&2 || true
	for pod in $("$KUBECTL" --namespace "$NAMESPACE" get pods -o name 2>/dev/null); do
		echo "── logs $pod" >&2
		"$KUBECTL" --namespace "$NAMESPACE" logs "$pod" --all-containers --tail=60 >&2 || true
	done
}

cleanup() {
	status=$?
	if [ "$status" -ne 0 ]; then
		diagnostics
		echo "✗ failed at ${failed_at:-an unknown point} (exit $status)" >&2
	fi
	for pid in "${pids[@]}"; do kill "$pid" 2>/dev/null || true; done
	if [ -z "${E2E_KEEP:-}" ]; then "$KIND" delete cluster --name "$CLUSTER" >/dev/null 2>&1 || true; fi
	rm -rf "$work"
	exit "$status"
}
trap cleanup EXIT

# Every helm and kubectl call talks to the kind cluster through a kubeconfig of
# its own, never to whatever cluster the caller's environment points at.
export KUBECONFIG=$work/kubeconfig

echo "── cluster $CLUSTER"
"$KIND" delete cluster --name "$CLUSTER" >/dev/null 2>&1 || true
"$KIND" create cluster --name "$CLUSTER" --kubeconfig "$KUBECONFIG" --wait 180s
"$KUBECTL" version >/dev/null 2>&1 || fail "the kind cluster $CLUSTER is not reachable with the kubeconfig $KUBECONFIG"
"$KIND" load docker-image "$IMAGE" --name "$CLUSTER"

echo "── CloudNativePG $CNPG_VERSION"
manifest=$work/cnpg.yaml
curl -fsSL --retry 5 -o "$manifest" \
	"https://github.com/cloudnative-pg/cloudnative-pg/releases/download/v$CNPG_VERSION/cnpg-$CNPG_VERSION.yaml"
echo "$CNPG_SHA256  $manifest" | sha256sum -c - >/dev/null || fail "cnpg-$CNPG_VERSION.yaml does not match its pinned SHA-256"
"$KUBECTL" apply --server-side -f "$manifest" >/dev/null
"$KUBECTL" --namespace cnpg-system rollout status deployment/cnpg-controller-manager --timeout=300s

echo "── install"
"$KUBECTL" create namespace "$NAMESPACE"
repository=${IMAGE%:*}
tag=${IMAGE##*:}
values=(-f "$chart/ci/kind-values.yaml")
apply() {
	"$HELM" upgrade --install plux "$chart" --namespace "$NAMESPACE" "${values[@]}" \
		--set image.repository="$repository" --set image.tag="$tag" --set image.pullPolicy=Never "$@"
}
install() { apply --wait --timeout 15m "$@"; }
install
"$KUBECTL" --namespace "$NAMESPACE" wait --for=condition=Ready cluster/plux-pg --timeout=300s

test_chart() { "$HELM" test plux --namespace "$NAMESPACE" --logs --timeout 5m; }
echo "── helm test"
test_chart

echo "── the ussd role"
k() { "$KUBECTL" --namespace "$NAMESPACE" "$@"; }
openssl req -x509 -newkey ec -pkeyopt ec_paramgen_curve:prime256v1 -nodes -days 1 -subj /CN=ussd.example.com \
	-addext subjectAltName=DNS:ussd.example.com -keyout "$work/ussd.key" -out "$work/ussd.crt" 2>/dev/null
k create secret tls plux-ussd-tls --cert="$work/ussd.crt" --key="$work/ussd.key"
k apply -f - <<'YAML'
apiVersion: v1
kind: PersistentVolumeClaim
metadata: {name: plux-ussd-runtime}
spec:
  accessModes: [ReadWriteOnce]
  resources: {requests: {storage: 16Mi}}
YAML
values+=(-f "$chart/ci/kind-ussd-values.yaml" --set studio.enabled=false)
# One pod makes the keys. It cannot be ready, so nothing waits for it.
apply --set ussd.replicas=1
request=
for _ in $(seq 1 120); do
	request=$(k logs deployment/plux-ussd -c plux 2>/dev/null | sed -n 's/.*"enrolmentRequest":"\([^"]*\)".*/\1/p' | tail -n 1) || true
	[ -n "$request" ] && break
	sleep 2
done
[ -n "$request" ] || fail "the ussd role wrote no enrolment request"
printf '%s' "$request" >"$work/enrolment"
ready=$(k get deployment plux-ussd -o jsonpath='{.status.readyReplicas}')
[ "${ready:-0}" = 0 ] || fail "the ussd role is ready without an enrolment (USSD-031)"

seeded=$(k exec deploy/plux-worker -- /usr/local/bin/plux-server seed -config /etc/plux/plux.yaml -out -)
value() { printf '%s\n' "$seeded" | sed -n "s/^PLUX_DEV_$1=//p" | head -n 1; }
ORG=$(value ORGANIZATION)
APP=$(value APP)
export PLUX_TOKEN
PLUX_TOKEN=$(value TOKEN)
[ -n "$ORG" ] && [ -n "$APP" ] && [ -n "$PLUX_TOKEN" ] || fail "seed did not print an organisation, an app and a token"
(cd "$repo/backend" && "$GO" build -o "$work/plux" ./cmd/plux)
k port-forward svc/plux-api 18080:8080 >/dev/null 2>&1 &
pids+=("$!")
curl -fsS --retry 30 --retry-all-errors --retry-delay 2 -o /dev/null http://127.0.0.1:18080/livez
# Enrolling needs a step-up (SEC-103). As in restore-drill.sh, a loop plays the
# person at the browser; the CLI's side of the request runs for real.
primary=$(k get pod -l cnpg.io/cluster=plux-pg,cnpg.io/instanceRole=primary -o jsonpath='{.items[0].metadata.name}')
(
	while :; do
		k exec "$primary" -c postgres -- psql -qAt -d plux -c \
			"update step_up_requests set state = 'approved', approved_at = now(), challenge = null where kind = 'cli' and state = 'pending'" >/dev/null 2>&1 || true
		sleep 1
	done
) &
approver=$!
pids+=("$approver")
PLUX_PUBLIC_URL=https://plux.example.com "$work/plux" ussd runtimes enrol --server http://127.0.0.1:18080 \
	--name cluster-test --request "$work/enrolment" --scope "$ORG/$APP" --json >"$work/runtime.json"
kill "$approver"
runtime=$(sed -n 's/.*"id": *"\([^"]*\)".*/\1/p' "$work/runtime.json" | head -n 1)
[ -n "$runtime" ] || fail "the enrolment returned no identifier"
values+=(--set "ussd.runtimeID=$runtime")
install
test_chart

echo "── rolling upgrade"
# A new pod annotation rolls every role; the pre-upgrade hook migrates first.
install --set api.podAnnotations.e2e-roll=1 --set worker.podAnnotations.e2e-roll=1 --set ussd.podAnnotations.e2e-roll=1
test_chart

echo "── failover: Valkey master"
master=$("$KUBECTL" --namespace "$NAMESPACE" exec plux-valkey-1 -c sentinel -- sh -c \
	'valkey-cli --tls --cacert /tls/ca.crt -p 26379 sentinel get-master-addr-by-name plux | head -n 1')
echo "master: $master"
"$KUBECTL" --namespace "$NAMESPACE" delete pod "${master%%.*}" --wait=true
"$KUBECTL" --namespace "$NAMESPACE" rollout status statefulset/plux-valkey --timeout=300s
test_chart

echo "── failover: PostgreSQL primary"
"$KUBECTL" --namespace "$NAMESPACE" delete pod -l cnpg.io/cluster=plux-pg,cnpg.io/instanceRole=primary --wait=true
"$KUBECTL" --namespace "$NAMESPACE" wait --for=condition=Ready cluster/plux-pg --timeout=300s
test_chart

echo "✓ kind end-to-end: install, helm test, the ussd role enrolled, rolling upgrade and two failovers"
