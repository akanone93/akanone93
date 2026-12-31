// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package api

import (
	"context"
	"fmt"
	"net/http"
	"sync"
	"time"

	"connectrpc.com/connect"
	"google.golang.org/protobuf/proto"
	"google.golang.org/protobuf/types/known/timestamppb"

	"github.com/nightCode42/plux3/backend/edition"
	"github.com/nightCode42/plux3/backend/internal/ai/proposal"
	"github.com/nightCode42/plux3/backend/internal/ai/setup"
	"github.com/nightCode42/plux3/backend/internal/analytics"
	"github.com/nightCode42/plux3/backend/internal/approval"
	"github.com/nightCode42/plux3/backend/internal/archive"
	"github.com/nightCode42/plux3/backend/internal/auditexport"
	"github.com/nightCode42/plux3/backend/internal/auth"
	"github.com/nightCode42/plux3/backend/internal/breakglass"
	"github.com/nightCode42/plux3/backend/internal/compliance"
	"github.com/nightCode42/plux3/backend/internal/device"
	"github.com/nightCode42/plux3/backend/internal/devsession"
	"github.com/nightCode42/plux3/backend/internal/document"
	"github.com/nightCode42/plux3/backend/internal/dsr"
	"github.com/nightCode42/plux3/backend/internal/experiment"
	"github.com/nightCode42/plux3/backend/internal/freeze"
	"github.com/nightCode42/plux3/backend/internal/function"
	"github.com/nightCode42/plux3/backend/internal/gateway"
	"github.com/nightCode42/plux3/backend/internal/gitsync"
	"github.com/nightCode42/plux3/backend/internal/golden"
	"github.com/nightCode42/plux3/backend/internal/inapp"
	"github.com/nightCode42/plux3/backend/internal/library"
	"github.com/nightCode42/plux3/backend/internal/localisation"
	"github.com/nightCode42/plux3/backend/internal/messaging"
	"github.com/nightCode42/plux3/backend/internal/notify"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/preferences"
	"github.com/nightCode42/plux3/backend/internal/push"
	"github.com/nightCode42/plux3/backend/internal/reconstruct"
	"github.com/nightCode42/plux3/backend/internal/release"
	"github.com/nightCode42/plux3/backend/internal/releasereq"
	"github.com/nightCode42/plux3/backend/internal/replay"
	"github.com/nightCode42/plux3/backend/internal/rollout"
	"github.com/nightCode42/plux3/backend/internal/runtimes"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/search"
	"github.com/nightCode42/plux3/backend/internal/seccfg"
	"github.com/nightCode42/plux3/backend/internal/shellupdate"
	"github.com/nightCode42/plux3/backend/internal/storage/idempotency"
	"github.com/nightCode42/plux3/backend/internal/studioevents"
	"github.com/nightCode42/plux3/backend/internal/telemetry"
	"github.com/nightCode42/plux3/backend/internal/tenancy"
	"github.com/nightCode42/plux3/backend/internal/testrun"
	"github.com/nightCode42/plux3/backend/internal/ussd/connections"
	"github.com/nightCode42/plux3/backend/internal/ussd/ending"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/registry"
	ussdpush "github.com/nightCode42/plux3/backend/internal/ussd/push"
	"github.com/nightCode42/plux3/backend/internal/ussd/routing"
	"github.com/nightCode42/plux3/backend/internal/ussd/simulator/preview"
)

// Handlers are the ConnectRPC services of this phase. They authenticate
// (through the interceptor), resolve the principal, translate between
// the wire and the domain, and delegate; nothing here decides what is
// allowed or stores anything (L-1).
type Handlers struct {
	Auth *auth.Service
	// Authenticator re-checks a long-lived stream's credential quietly
	// (SEC-101, GOV-005); nil leaves such streams unrefreshed-and-refused.
	Authenticator Authenticator
	Tenancy       *tenancy.Service
	Documents     *document.Service
	// Translations serves LocalisationService (I18N-009); nil leaves it
	// unmounted.
	Translations *localisation.Service
	// Approvals serves ApprovalService (GOV-020 to GOV-023); nil leaves it
	// unmounted.
	Approvals *approval.Service
	// Emergencies serves BreakGlassService (GOV-024); nil leaves it
	// unmounted.
	Emergencies *breakglass.Service
	// DevSessions serves the sessions and pairing of DevSessionService
	// (DEV-002, DEV-003); nil answers them Unimplemented.
	DevSessions *devsession.Service
	// Freezes serves FreezeService (GOV-025); nil leaves it unmounted.
	Freezes *freeze.Service
	// ShortCodes serves UssdService (USSD-012 to USSD-014, CHN-024); nil
	// leaves it unmounted.
	ShortCodes *routing.Service
	// UssdTelemetry serves the metering and test numbers of UssdService
	// (CHN-030, USSD-038); nil answers them Unimplemented.
	UssdTelemetry *UssdTelemetry
	// Connections serves UssdAdapterService (USSD-002, USSD-010); nil leaves
	// it unmounted.
	Connections *connections.Service
	// Simulator serves UssdSimulatorService (USSD-003, STU-135); nil leaves
	// it unmounted.
	Simulator *preview.Service
	// Identities serves UssdIdentityService (USSD-020, USSD-026); nil leaves it
	// unmounted.
	Identities *registry.Service
	// Messaging serves MessagingService (CHN-027, USSD-030); nil leaves it
	// unmounted.
	Messaging *messaging.Service
	// UssdPushes serves UssdPushService (USSD-029); nil leaves it unmounted.
	UssdPushes *ussdpush.Service
	// UssdEndings ends the running sessions of a person (USSD-020).
	UssdEndings *ending.Service
	// InApp keeps what waits for a person in the app, for the approvals of
	// ScaService (USSD-028); nil leaves them unimplemented.
	InApp *inapp.Service
	// Runtimes serves ServerRuntimeService (USSD-031, USSD-032); nil leaves it
	// unmounted.
	Runtimes *runtimes.Service
	// Reports serves ComplianceService (GOV-026); nil leaves it
	// unmounted.
	Reports *compliance.Service
	// Goldens serves GoldenService (TST-003); nil leaves it unmounted.
	Goldens *golden.Service
	// Archives and Shells serve AppProjectService (STU-022 to STU-024,
	// GEN-004); nil leaves it unmounted.
	Archives *archive.Service
	Shells   *shellupdate.Service
	// TestRuns serves TestRunService (TST-002); nil leaves it unmounted.
	TestRuns *testrun.Service
	// ReleaseRequests serves ReleaseRequestService (STU-100); nil leaves it
	// unmounted.
	ReleaseRequests *releasereq.Service
	// Library serves the authoring calls of TemplateService and
	// ComponentService (STU-080); nil refuses them as unavailable.
	Library *library.Service
	// Searches serves SearchService (SRV-061); nil leaves it unmounted.
	Searches *search.Service
	// StudioStream serves StudioEventsService (STU-075); nil leaves it
	// unmounted.
	StudioStream *studioevents.Service
	// UserPreferences serves PreferencesService (STU-014, STU-015,
	// STU-058); nil leaves it unmounted.
	UserPreferences *preferences.Service
	// GitExports serves GitExportService (GOV-011); nil leaves it
	// unmounted.
	GitExports *gitsync.Service
	// Proposals and AISetup serve AiService and AiProviderService (AI-001 to
	// AI-006); nil leaves them unmounted.
	Proposals *proposal.Service
	AISetup   *setup.Service
	Releases  *release.Service
	Devices   *device.Service
	Events    *telemetry.Service
	// Replays serves ReplayService (ANL-050); nil leaves it unmounted.
	Replays *replay.Service
	// Analytics serves AnalyticsService (ANL-010, ANL-011); nil leaves it
	// unmounted.
	Analytics *analytics.Service
	// SecurityConfig serves SecurityAdminService (SEC-182); nil leaves
	// the service unmounted.
	SecurityConfig *seccfg.Service
	// AuditCheckpoints lists the signed audit checkpoints (SEC-141); nil
	// answers ListAuditCheckpoints with Unimplemented.
	AuditCheckpoints CheckpointSource
	// Gateway serves GatewayService and ScaService (SEC-030–SEC-032); nil
	// leaves them unmounted. Upstreams and Exchange serve the upstream
	// registry and ExchangeUserToken.
	Gateway   *gateway.Gateway
	Upstreams *gateway.Registry
	Exchange  *gateway.Exchanger
	// Configs administers server-held configuration values and LiveConfig
	// serves the live ones to devices (DAT-090, DAT-094); nil answers
	// Unimplemented.
	Configs    *gateway.Configs
	LiveConfig *gateway.ConfigResolver
	// AuditExport serves AuditService (SEC-143); nil leaves it unmounted.
	AuditExport *auditexport.Service
	// Reconstruction serves the reconstruction calls of AuditService
	// (SEC-142); nil leaves them unimplemented.
	Reconstruction *reconstruct.Service
	// DataSubjects serves DataSubjectService (SEC-162); nil leaves it
	// unmounted.
	DataSubjects *dsr.Service
	// Rollouts serves RolloutService (REL-050 to REL-053); nil leaves it
	// unmounted.
	Rollouts *rollout.Service
	// Experiments serves FlagService and ExperimentService (ABT-001,
	// ABT-006); nil leaves them unmounted.
	Experiments *experiment.Service
	// Edition answers what the licence allows (GOV-030); nil is the
	// community provider.
	Edition edition.Provider
	// InstallationState supplies what InstallationService reports; nil
	// reports nothing.
	InstallationState InstallationReader
	// Functions administers functions (FN-006, FN-016); nil leaves
	// FunctionAdminService unmounted.
	Functions *function.Service
	// Notify serves NotificationService and WebhookService (SRV-062,
	// SRV-063); nil leaves them unmounted.
	Notify *notify.Service
	// Push stores device push tokens (SYN-060); nil refuses them as a
	// server with silent push off does.
	Push *push.Service
	// FunctionHosting serves FunctionHostService to the function runner on
	// the internal listener (ADR-0064); nil leaves it unmounted.
	FunctionHosting *function.Host
	// FunctionInvoker serves FunctionService to devices (FN-020); nil
	// leaves it unmounted.
	FunctionInvoker *function.Invoker
	Idempotency     *idempotency.Store
	Pages           *Pages
	// Limiter counts calls per principal and organisation when an
	// organisation tightens api.requestsPerMinute (SRV-065, LIM-002).
	Limiter RateLimiter
	// Limits are the installation's limits.
	Limits limits.Set
	// Now is the clock; nil uses time.Now.
	Now func() time.Time

	// orgLimits caches each organisation's effective principal allowance
	// for a minute, so the tightening costs one query a minute rather
	// than one a call.
	mu        sync.Mutex
	orgLimits map[string]orgLimit
}

// orgLimit is one cached allowance.
type orgLimit struct {
	perMinute int64
	until     time.Time
}

// now returns the current time.
func (h *Handlers) now() time.Time {
	if h.Now != nil {
		return h.Now()
	}
	return time.Now()
}

// identity returns the authenticated caller.
func identity(ctx context.Context) (auth.Identity, error) {
	id, ok := IdentityFrom(ctx)
	if !ok {
		return auth.Identity{}, plxerr.New(plxerr.AuthenticationRequired, "this call needs a session or an access token")
	}
	return id, nil
}

// principal resolves the caller in the organisation the call acts in:
// the one its token is bound to, or the one named by the request or the
// X-Plux-Organization header, which must agree when both are given.
func (h *Handlers) principal(ctx context.Context, header http.Header, requestOrg string) (auth.Principal, error) {
	id, err := identity(ctx)
	if err != nil {
		return auth.Principal{}, err
	}
	p, err := h.resolve(ctx, id, header, requestOrg)
	if err != nil {
		return auth.Principal{}, err
	}
	if err := h.organisationRate(ctx, p); err != nil {
		return auth.Principal{}, err
	}
	return p, nil
}

// resolve resolves an identity to its principal in the organisation the
// request or the X-Plux-Organization header names.
func (h *Handlers) resolve(ctx context.Context, id auth.Identity, header http.Header, requestOrg string) (auth.Principal, error) {
	org := requestOrg
	if named := header.Get(OrganizationHeader); named != "" {
		if org != "" && org != named {
			return auth.Principal{}, plxerr.New(plxerr.InvalidStructure,
				"the request and the %s header name different organisations", OrganizationHeader)
		}
		org = named
	}
	p, err := h.Auth.Resolve(ctx, id, org)
	if err != nil {
		return auth.Principal{}, err //nolint:wrapcheck // a domain error
	}
	return p, nil
}

// organisationRate applies an organisation's tighter allowance of calls
// per principal, when it has one (SRV-065, LIM-002). The installation's
// allowance is applied by the authentication interceptor to every call.
func (h *Handlers) organisationRate(ctx context.Context, p auth.Principal) error {
	if h.Limiter.Count == nil || h.Tenancy == nil {
		return nil
	}
	h.mu.Lock()
	cached, ok := h.orgLimits[p.OrganizationID]
	h.mu.Unlock()
	if !ok || h.now().After(cached.until) {
		set, err := h.Tenancy.OrganizationLimits(ctx, p.OrganizationID)
		if err != nil {
			return err //nolint:wrapcheck // a domain error
		}
		cached = orgLimit{perMinute: set.Get(limits.APIRequestsPerMinute), until: h.now().Add(time.Minute)}
		h.mu.Lock()
		if h.orgLimits == nil {
			h.orgLimits = map[string]orgLimit{}
		}
		h.orgLimits[p.OrganizationID] = cached
		h.mu.Unlock()
	}
	if cached.perMinute >= h.Limits.Get(limits.APIRequestsPerMinute) {
		return nil
	}
	_, err := h.Limiter.Allow(ctx, "rate:principal:"+p.OrganizationID+":"+p.Kind+":"+p.ID, cached.perMinute)
	return err
}

// Replayed is set on a response that repeats an earlier call with the
// same idempotency key (SRV-005).
const Replayed = "Idempotent-Replayed"

// mutate runs a state-changing call, honouring its idempotency key
// (SRV-005): the first call with a key acts and its result is kept for
// 24 hours; a repeat returns the kept result without acting. A call made
// without a credential — a sign-in, a device poll — is never replayed,
// because its result is itself a credential; its key is ignored.
func mutate[Req, Res any, PReq interface {
	*Req
	proto.Message
}, PRes interface {
	*Res
	proto.Message
}](ctx context.Context, h *Handlers, req *connect.Request[Req], fn func(context.Context) (*Res, error)) (*connect.Response[Res], error) {
	key := req.Header().Get(IdempotencyHeader)
	id, authenticated := IdentityFrom(ctx)
	if key == "" || !authenticated || h.Idempotency == nil {
		res, err := fn(ctx)
		if err != nil {
			return nil, err
		}
		return connect.NewResponse(res), nil
	}
	body, err := proto.MarshalOptions{Deterministic: true}.Marshal(PReq(req.Msg))
	if err != nil {
		return nil, fmt.Errorf("api: encode a request: %w", err)
	}
	call := idempotency.Call{Subject: id.Kind + ":" + id.ID, Key: key, Procedure: req.Spec().Procedure, Request: body}
	kept, done, err := h.Idempotency.Begin(ctx, call)
	if err != nil {
		return nil, err //nolint:wrapcheck // a domain error
	}
	if done {
		res := new(Res)
		if err := proto.Unmarshal(kept, PRes(res)); err != nil {
			return nil, fmt.Errorf("api: decode a kept result: %w", err)
		}
		out := connect.NewResponse(res)
		out.Header().Set(Replayed, "true")
		return out, nil
	}
	res, err := fn(ctx)
	if err != nil {
		_ = h.Idempotency.Abandon(ctx, call)
		return nil, err
	}
	encoded, err := proto.MarshalOptions{Deterministic: true}.Marshal(PRes(res))
	if err != nil {
		_ = h.Idempotency.Abandon(ctx, call)
		return nil, fmt.Errorf("api: encode a result: %w", err)
	}
	if err := h.Idempotency.Complete(ctx, call, encoded); err != nil {
		// The call acted; failing it now would invite a retry that acts
		// again. The key stays claimed, so a retry is refused instead.
		return connect.NewResponse(res), nil //nolint:nilerr // see above
	}
	return connect.NewResponse(res), nil
}

// read runs a call that changes nothing.
func read[Res any](ctx context.Context, fn func(context.Context) (*Res, error)) (*connect.Response[Res], error) {
	res, err := fn(ctx)
	if err != nil {
		return nil, err
	}
	return connect.NewResponse(res), nil
}

// ts converts a time for the wire; the zero time is absent.
func ts(t time.Time) *timestamppb.Timestamp {
	if t.IsZero() {
		return nil
	}
	return timestamppb.New(t)
}
