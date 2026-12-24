{{- /*
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: Apache-2.0

The plux-server configuration of each role (spec Appendix H), built from the
values. The shape mirrors deploy/compose/plux-*.yaml. Credentials are never
part of it: they arrive as PLUX_* environment variables (plux.dataEnv), which
the server reads in place of the file's values.
*/ -}}

{{- /* The sections the api, worker and ai roles share. Context: root. */ -}}
{{- define "plux.config.data" -}}
database:
  maxConnections: {{ .Values.postgresql.maxConnections }}
  migrateOnStart: {{ .Release.IsInstall }}
objectStorage:
  backend: s3
  bucket: {{ .Values.objectStorage.bucket | quote }}
  pathStyle: {{ .Values.objectStorage.pathStyle }}
  {{- if eq .Values.objectStorage.mode "seaweedfs" }}
  endpoint: {{ printf "http://%s:8333" (include "plux.seaweedName" .) | quote }}
  {{- else }}
  endpoint: {{ .Values.objectStorage.external.endpoint | quote }}
  {{- end }}
  {{- if .Values.objectStorage.region }}
  region: {{ .Values.objectStorage.region | quote }}
  {{- end }}
  {{- if .Values.objectStorage.cdnBaseURL }}
  cdnBaseURL: {{ .Values.objectStorage.cdnBaseURL | quote }}
  {{- else if eq .Values.objectStorage.mode "seaweedfs" }}
  cdnBaseURL: {{ printf "%s/v1/objects" (trimSuffix "/" .Values.server.publicBaseURL) | quote }}
  {{- end }}
cache:
  backend: valkey
signing:
  backend: {{ .Values.signing.backend | quote }}
  {{- if eq .Values.signing.backend "file" }}
  directory: /var/lib/plux/keys
  {{- else }}
  vault:
    address: {{ required "signing.vault.address is required when signing.backend is vault" .Values.signing.vault.address | quote }}
    {{- with .Values.signing.vault.mount }}
    mount: {{ . | quote }}
    {{- end }}
    {{- with .Values.signing.vault.namespace }}
    namespace: {{ . | quote }}
    {{- end }}
    {{- with .Values.signing.vault.wrapKey }}
    wrapKey: {{ . | quote }}
    {{- end }}
  {{- end }}
{{- end -}}

{{- /* The identity of a role on the internal network. Context: root, role. */ -}}
{{- define "plux.config.internalTLS" -}}
caFile: /etc/plux/internal/ca.crt
certFile: /etc/plux/internal/tls.crt
keyFile: /etc/plux/internal/tls.key
{{- end -}}

{{- define "plux.config.observability" -}}
observability:
  logFormat: json
  logLevel: {{ .Values.server.logLevel | quote }}
  {{- with .Values.server.otlpEndpoint }}
  otlpEndpoint: {{ . | quote }}
  {{- end }}
{{- end -}}

{{- /* Merges the chart's sections with the user's. Context: root, own, role. */ -}}
{{- define "plux.config.merged" -}}
{{- $role := index .root.Values .role -}}
{{- toYaml (mergeOverwrite (dict) (fromYaml .own) (deepCopy .root.Values.config) (deepCopy $role.config)) -}}
{{- end -}}

{{- define "plux.config.api" -}}
{{- $own := include "plux.config.api.own" . -}}
{{- include "plux.config.merged" (dict "root" . "own" $own "role" "api") -}}
{{- end -}}

{{- define "plux.config.api.own" -}}
server:
  roles: [api]
  listen: ":8080"
  publicBaseURL: {{ required "server.publicBaseURL is required" .Values.server.publicBaseURL | quote }}
  production: {{ .Values.server.production }}
  {{- if include "plux.apiTLS" . }}
  tls:
    certFile: /etc/plux/tls/tls.crt
    keyFile: /etc/plux/tls/tls.key
  {{- else }}
  behindTLSProxy: {{ .Values.server.behindTLSProxy }}
  {{- end }}
  {{- with .Values.server.trustedProxies }}
  trustedProxies: {{ toJson . }}
  {{- end }}
  shutdownGrace: {{ .Values.server.shutdownGrace | quote }}
  {{- if or .Values.functions.enabled .Values.ussd.enabled }}
  internalListen: ":8443"
  internalTLS:
    {{- include "plux.config.internalTLS" . | nindent 4 }}
  {{- end }}
{{ include "plux.config.data" . }}
{{ include "plux.config.observability" . }}
{{- if .Values.ussd.enabled }}
# The api role warns about connections outside the region (USSD-037).
ussd:
  dataResidencyRegion: {{ .Values.ussd.dataResidencyRegion | quote }}
{{- end }}
devSession:
  enabledEnvironments: {{ toJson .Values.devSession.enabledEnvironments }}
  idleTimeout: {{ .Values.devSession.idleTimeout | quote }}
  pingInterval: {{ .Values.devSession.pingInterval | quote }}
{{- if .Values.ai.enabled }}
ai:
  enabled: true
egress:
  {{- include "plux.config.models" . | nindent 2 }}
{{- end }}
{{- if .Values.functions.enabled }}
functions:
  runnerURL: {{ printf "https://%s-fnrunner:8445" (include "plux.fullname" .) | quote }}
{{- end }}
{{- end -}}

{{- define "plux.config.worker" -}}
{{- $own := include "plux.config.worker.own" . -}}
{{- include "plux.config.merged" (dict "root" . "own" $own "role" "worker") -}}
{{- end -}}

{{- define "plux.config.worker.own" -}}
server:
  roles: [worker]
  publicBaseURL: {{ required "server.publicBaseURL is required" .Values.server.publicBaseURL | quote }}
  production: {{ .Values.server.production }}
  shutdownGrace: {{ .Values.server.shutdownGrace | quote }}
  {{- if or (and .Values.functions.enabled .Values.builder.enabled) .Values.renderWorker.enabled }}
  internalTLS:
    {{- include "plux.config.internalTLS" . | nindent 4 }}
  {{- end }}
{{ include "plux.config.data" . }}
{{ include "plux.config.observability" . }}
{{- if and .Values.functions.enabled .Values.builder.enabled }}
builder:
  address: {{ printf "https://%s-builder:8446" (include "plux.fullname" .) | quote }}
{{- end }}
{{- if .Values.renderWorker.enabled }}
renderWorker:
  address: {{ printf "https://%s-render-worker:8443" (include "plux.fullname" .) | quote }}
{{- end }}
{{- end -}}

{{- /*
Who the ai role is and which models are the installation's own (ADR-0134). The
api and ai roles tell a local provider by it, and the egress role lets the ai
role alone reach those hosts. Context: root.
*/ -}}
{{- define "plux.config.models" -}}
ai:
  clientName: {{ printf "%s-ai" (include "plux.fullname" .) | quote }}
  privateHosts: {{ toJson .Values.ai.privateHosts }}
{{- end -}}

{{- /* Asks models; reaches them through the egress role and signs nothing. */ -}}
{{- define "plux.config.ai" -}}
{{- $own := include "plux.config.ai.own" . -}}
{{- include "plux.config.merged" (dict "root" . "own" $own "role" "ai") -}}
{{- end -}}

{{- define "plux.config.ai.own" -}}
server:
  roles: [ai]
  publicBaseURL: {{ required "server.publicBaseURL is required" .Values.server.publicBaseURL | quote }}
  production: {{ .Values.server.production }}
  shutdownGrace: {{ .Values.server.shutdownGrace | quote }}
{{ include "plux.config.data" . }}
{{ include "plux.config.observability" . }}
ai:
  enabled: true
  egressAddr: {{ printf "%s-egress:8444" (include "plux.fullname" .) | quote }}
  internalTLS:
    {{- include "plux.config.internalTLS" . | nindent 4 }}
egress:
  {{- include "plux.config.models" . | nindent 2 }}
{{- end -}}

{{- /* The runner holds no database, storage or signing credential (L-4). */ -}}
{{- define "plux.config.fnrunner" -}}
{{- $own := include "plux.config.fnrunner.own" . -}}
{{- include "plux.config.merged" (dict "root" . "own" $own "role" "fnrunner") -}}
{{- end -}}

{{- define "plux.config.fnrunner.own" -}}
server:
  roles: [fnrunner]
  production: {{ .Values.server.production }}
  shutdownGrace: {{ .Values.server.shutdownGrace | quote }}
{{ include "plux.config.observability" . }}
fnrunner:
  listen: ":8445"
  internalTLS:
    {{- include "plux.config.internalTLS" . | nindent 4 }}
  apiURL: {{ printf "https://%s-api-internal:8443" (include "plux.fullname" .) | quote }}
  egressAddr: {{ printf "%s-egress:8444" (include "plux.fullname" .) | quote }}
  artifactKeys:
    {{- required "functions.artifactKeys must list the public key of signing.keys.functionArtifact when functions.enabled" .Values.functions.artifactKeys | toYaml | nindent 4 }}
{{- end -}}

{{- /* The only route from the runner and the ai role to the internet; no credential. */ -}}
{{- define "plux.config.egress" -}}
{{- $own := include "plux.config.egress.own" . -}}
{{- include "plux.config.merged" (dict "root" . "own" $own "role" "egress") -}}
{{- end -}}

{{- define "plux.config.egress.own" -}}
server:
  roles: [egress]
  production: {{ .Values.server.production }}
  shutdownGrace: {{ .Values.server.shutdownGrace | quote }}
{{ include "plux.config.observability" . }}
egress:
  listen: ":8444"
  internalTLS:
    {{- include "plux.config.internalTLS" . | nindent 4 }}
  {{- if .Values.ai.enabled }}
  {{- include "plux.config.models" . | nindent 2 }}
  {{- end }}
{{- end -}}

{{- /* Compiles function sources in a sandbox; no credential, signs nothing. */ -}}
{{- define "plux.config.builder" -}}
{{- $own := include "plux.config.builder.own" . -}}
{{- include "plux.config.merged" (dict "root" . "own" $own "role" "builder") -}}
{{- end -}}

{{- define "plux.config.builder.own" -}}
server:
  roles: [builder]
  production: {{ .Values.server.production }}
  shutdownGrace: {{ .Values.server.shutdownGrace | quote }}
{{ include "plux.config.observability" . }}
builder:
  listen: ":8446"
  internalTLS:
    {{- include "plux.config.internalTLS" . | nindent 4 }}
  sandbox: namespaces
  sdkDir: /opt/plux/sdk/plux-fn
  wasmOpt: [bun, /opt/binaryen/node_modules/binaryen/bin/wasm-opt]
  workDir: /var/lib/plux/build
  {{- if .Values.builder.cache.sizeGi }}
  # One build cache per organisation (ADR-0107), kept to 90% of its volume.
  cacheDir: /var/cache/plux/build
  cacheBytes: {{ mul .Values.builder.cache.sizeGi 966367641 }}
  {{- end }}
  concurrency: 1
  identity: {{ printf "%s-builder" (include "plux.fullname" .) | quote }}
{{- end -}}

{{- /*
The ussd role (USSD-001, DEP-061): no main database, object storage or keys of
the api and worker roles (L-8). Its database URL and the Valkey URL are
environment variables.
*/ -}}
{{- define "plux.config.ussd" -}}
{{- $own := include "plux.config.ussd.own" . -}}
{{- include "plux.config.merged" (dict "root" . "own" $own "role" "ussd") -}}
{{- end -}}

{{- define "plux.config.ussd.own" -}}
{{- $u := .Values.ussd -}}
{{- $api := printf "https://%s-api-internal:8443" (include "plux.fullname" .) -}}
server:
  roles: [ussd]
  production: {{ .Values.server.production }}
  shutdownGrace: {{ .Values.server.shutdownGrace | quote }}
database:
  maxConnections: {{ .Values.postgresql.maxConnections }}
cache:
  backend: valkey
signing:
  backend: {{ .Values.signing.backend | quote }}
  {{- if eq .Values.signing.backend "file" }}
  # Development only: the keys are gone with the pod (SEC-056).
  directory: /var/lib/plux/keys
  {{- else }}
  vault:
    address: {{ required "signing.vault.address is required when signing.backend is vault" .Values.signing.vault.address | quote }}
    {{- with .Values.signing.vault.mount }}
    mount: {{ . | quote }}
    {{- end }}
    {{- with .Values.signing.vault.namespace }}
    namespace: {{ . | quote }}
    {{- end }}
  {{- end }}
{{ include "plux.config.observability" . }}
ussd:
  listen: ":8447"
  {{- if $u.tls.existingSecret }}
  tls:
    certFile: /etc/plux/tls/tls.crt
    keyFile: /etc/plux/tls/tls.key
    {{- if $u.tls.clientCASecret }}
    clientCAFile: /etc/plux/gateway-ca/ca.crt
    {{- end }}
  {{- else if .Values.server.production }}
  {{- fail "ussd.tls.existingSecret is required in production: the gateways call the role over TLS" }}
  {{- end }}
  internalTLS:
    {{- include "plux.config.internalTLS" . | nindent 4 }}
  apiURL: {{ default $api $u.apiURL | quote }}
  gatewayURL: {{ default $api $u.gatewayURL | quote }}
  runtimeID: {{ $u.runtimeID | quote }}
  {{- with $u.trustedRoots }}
  trustedRoots:
    {{- toYaml . | nindent 4 }}
  {{- end }}
  requireTrustedRoots: {{ $u.requireTrustedRoots }}
  dataResidencyRegion: {{ $u.dataResidencyRegion | quote }}
  drainTimeout: {{ .Values.server.shutdownGrace | quote }}
{{- end -}}
