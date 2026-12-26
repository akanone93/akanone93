// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package setup

import (
	"context"
	"fmt"
	"net/netip"
	"net/url"
	"regexp"
	"slices"
	"strings"
	"time"
	"unicode"

	"github.com/jackc/pgx/v5"
	"github.com/jackc/pgx/v5/pgtype"

	"github.com/nightCode42/plux3/backend/internal/audit"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/signing"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
)

// Provider is a service that speaks the chat completions API.
type Provider struct {
	ID        string
	Key, Name string
	BaseURL   string
	// CredentialHint shows the last characters of the credential.
	CredentialHint string
	Enabled        bool
	// Installation is true for a provider of the installation, Local when its
	// models run inside it.
	Installation, Local bool
	// OfferedToAll and OfferedTo say who may use a provider of the
	// installation. They are empty for an organisation, which has no business
	// knowing whom else it is offered to.
	OfferedToAll         bool
	OfferedTo            []string
	Models               []Model
	CreatedAt, UpdatedAt time.Time
}

// ProviderSpec is what an administrator says about a provider.
type ProviderSpec struct {
	Name, BaseURL string
	// Credential is sent as a bearer token; on an update, empty keeps the
	// stored one and ClearCredential removes it.
	Credential      string
	ClearCredential bool
	Enabled         bool
	OfferedToAll    bool
	OfferedTo       []string
}

var keyForm = regexp.MustCompile(`^[a-z0-9]([a-z0-9-]{0,62}[a-z0-9])?$`)

// nameLength bounds the names people see, in characters.
const nameLength = 120

// credentialLength bounds a credential, in bytes; the longest known are
// signed tokens of a few kilobytes.
const credentialLength = 8192

// check validates and normalises a specification in a scope.
func (s *Service) check(sc Scope, spec *ProviderSpec) error {
	spec.Name = strings.TrimSpace(spec.Name)
	if spec.Name == "" || len([]rune(spec.Name)) > nameLength {
		return plxerr.New(plxerr.InvalidFormat, "a provider has a name of up to %d characters", nameLength)
	}
	var err error
	if spec.BaseURL, err = s.address(sc, spec.BaseURL); err != nil {
		return err
	}
	spec.Credential = strings.TrimSpace(spec.Credential)
	if len(spec.Credential) > credentialLength || strings.ContainsFunc(spec.Credential, func(r rune) bool { return r > unicode.MaxASCII || r <= ' ' || r == 0x7f }) {
		return plxerr.New(plxerr.InvalidFormat, "a credential is up to %d printable characters without spaces", credentialLength)
	}
	if spec.Credential != "" && spec.ClearCredential {
		return plxerr.New(plxerr.InvalidFormat, "give a credential or remove it, not both")
	}
	if sc.organizationID != "" && (spec.OfferedToAll || len(spec.OfferedTo) > 0) {
		return plxerr.New(plxerr.InvalidFormat, "only a provider of the installation is offered to organisations")
	}
	if spec.OfferedToAll {
		spec.OfferedTo = nil
	}
	spec.OfferedTo = slices.Compact(slices.Sorted(slices.Values(spec.OfferedTo)))
	return nil
}

// address validates a base URL and returns it as stored. An address people
// copy from a provider's examples works too: the end that names the call
// itself is taken off.
//
// Credentials and conversations travel over TLS; the one exception is a
// model server inside the installation, which the operator has listed.
func (s *Service) address(sc Scope, raw string) (string, error) {
	u, err := url.Parse(strings.TrimSpace(raw))
	if err != nil || u.Host == "" || u.User != nil || u.RawQuery != "" || u.Fragment != "" || u.Opaque != "" {
		return "", plxerr.New(plxerr.InvalidFormat, "the address of a provider is a URL such as https://api.example.com/v1, without credentials or a query")
	}
	u.Scheme, u.Host = strings.ToLower(u.Scheme), strings.ToLower(u.Host)
	u.Path = strings.TrimRight(strings.TrimSuffix(strings.TrimRight(u.Path, "/"), "/chat/completions"), "/")
	u.RawPath = ""
	if _, err := netip.ParseAddr(u.Hostname()); err == nil {
		return "", plxerr.New(plxerr.InvalidFormat, "name the host of a provider: an address is refused by the egress proxy")
	}
	out := u.String()
	local := sc.organizationID == "" && s.o.Local(out)
	if u.Scheme != "https" && (u.Scheme != "http" || !local) {
		return "", plxerr.New(plxerr.InvalidFormat,
			"a provider is reached over https; http is for a model server inside the installation, listed in egress.ai.privateHosts and added by an installation administrator")
	}
	return out, nil
}

// hostOf returns the host and the origin of a base URL.
func hostOf(baseURL string) (host, origin string) {
	u, err := url.Parse(baseURL)
	if err != nil {
		return "", ""
	}
	return u.Hostname(), u.Scheme + "://" + u.Host
}

// binding ties a sealed credential to its provider.
func binding(id pgtype.UUID) []byte { return []byte("ai-provider:" + storage.ID(id)) }

// open opens the credential of a provider; nil when it has none.
func (s *Service) open(ctx context.Context, row dbgen.AiProvider) ([]byte, error) {
	if len(row.Secret) == 0 {
		return nil, nil
	}
	sealed, err := signing.DecodeSealed(row.Secret)
	if err != nil {
		return nil, fmt.Errorf("setup: %w", err)
	}
	credential, err := signing.Open(ctx, s.o.Crypter, sealed, binding(row.ID))
	if err != nil {
		return nil, fmt.Errorf("setup: %w", err)
	}
	return credential, nil
}

// seal seals a credential; nil for none.
func (s *Service) seal(ctx context.Context, id pgtype.UUID, credential string) (sealed []byte, hint string, err error) {
	if credential == "" {
		return nil, "", nil
	}
	value, err := signing.Seal(ctx, s.o.Crypter, []byte(credential), binding(id))
	if err != nil {
		return nil, "", fmt.Errorf("setup: %w", err)
	}
	return value.Encode(), value.Hint, nil
}

// provider converts a stored provider for a scope.
func (s *Service) provider(sc Scope, row dbgen.AiProvider) Provider {
	p := Provider{
		ID: storage.ID(row.ID), Key: row.Key, Name: row.Name, BaseURL: row.BaseUrl, CredentialHint: row.SecretHint,
		Enabled: row.Enabled, Installation: !row.OrganizationID.Valid,
		CreatedAt: storage.Time(row.CreatedAt), UpdatedAt: storage.Time(row.UpdatedAt),
	}
	p.Local = s.local(row)
	switch {
	case sc.organizationID == "":
		p.OfferedToAll = row.OfferedToAll
		for _, id := range row.OfferedTo {
			p.OfferedTo = append(p.OfferedTo, storage.ID(id))
		}
	case p.Installation:
		p.CredentialHint = "" // the installation's business
	}
	return p
}

// local reports whether a provider's models run inside the installation:
// its administrator added it and the operator listed its host (ADR-0134).
func (s *Service) local(row dbgen.AiProvider) bool {
	return !row.OrganizationID.Valid && s.o.Local(row.BaseUrl)
}

// owned reads a provider the scope administers. One it only uses, or does
// not know, is reported as not found.
func owned(ctx context.Context, q *dbgen.Queries, sc Scope, id string) (dbgen.AiProvider, error) {
	uid, err := parseID(id, "provider")
	if err != nil {
		return dbgen.AiProvider{}, err
	}
	row, err := q.GetAIProvider(ctx, uid)
	if err != nil {
		return dbgen.AiProvider{}, failure(err, "AI provider")
	}
	if storage.ID(row.OrganizationID) != sc.organizationID {
		return dbgen.AiProvider{}, plxerr.New(plxerr.ResourceNotFound, "no such AI provider")
	}
	return row, nil
}

// offered converts the organisations a provider is offered to.
func offered(ids []string) ([]pgtype.UUID, error) {
	out := make([]pgtype.UUID, 0, len(ids))
	for _, id := range ids {
		uid, err := parseID(id, "organisation")
		if err != nil {
			return nil, err
		}
		out = append(out, uid)
	}
	return out, nil
}

// detail is the audit detail of a provider: where it is, never the
// credential.
func detail(p Provider) string {
	_, origin := hostOf(p.BaseURL)
	return fmt.Sprintf("key=%s origin=%s enabled=%t offeredToAll=%t offeredTo=%s", p.Key, origin, p.Enabled, p.OfferedToAll, strings.Join(p.OfferedTo, ","))
}

// CreateProvider adds a provider to a scope.
func (s *Service) CreateProvider(ctx context.Context, sc Scope, key string, spec ProviderSpec) (Provider, error) {
	if err := s.permitted(); err != nil {
		return Provider{}, err
	}
	if !keyForm.MatchString(key) {
		return Provider{}, plxerr.New(plxerr.InvalidFormat, "a provider key is lower-case letters, digits and hyphens")
	}
	if err := s.check(sc, &spec); err != nil {
		return Provider{}, err
	}
	organizations, err := offered(spec.OfferedTo)
	if err != nil {
		return Provider{}, err
	}
	id, err := s.o.IDs.New()
	if err != nil {
		return Provider{}, fmt.Errorf("setup: %w", err)
	}
	uid := storage.MustUUID(id)
	sealed, hint, err := s.seal(ctx, uid, spec.Credential)
	if err != nil {
		return Provider{}, err
	}
	var out Provider
	err = s.inScope(ctx, sc, func(ctx context.Context, tx pgx.Tx, q *dbgen.Queries) error {
		n, err := q.CountAIProviders(ctx, sc.org())
		if err != nil {
			return failure(err, "AI provider")
		}
		if err := s.fits(ctx, tx, sc, limits.AiProvidersPerOrganization, n+1); err != nil {
			return err
		}
		row, err := q.CreateAIProvider(ctx, dbgen.CreateAIProviderParams{
			ID: uid, OrganizationID: sc.org(), Key: key, Name: spec.Name, BaseUrl: spec.BaseURL, Secret: sealed, SecretHint: hint,
			Enabled: spec.Enabled, OfferedToAll: spec.OfferedToAll, OfferedTo: organizations,
		})
		if err != nil {
			return failure(err, "AI provider")
		}
		out = s.provider(sc, row)
		return s.record(ctx, tx, sc, audit.AIProviderCreated, "ai_provider", out.ID, detail(out))
	})
	return out, err
}

// fits checks a count against a limit of the scope.
func (s *Service) fits(ctx context.Context, tx pgx.Tx, sc Scope, key limits.Key, n int64) error {
	lim, err := s.o.Limits(ctx, tx, sc.organizationID)
	if err != nil {
		return fmt.Errorf("setup: %w", err)
	}
	if limit := lim.Get(key); n > limit {
		return plxerr.New(plxerr.LimitExceeded, "the limit %s = %d is reached", key, limit)
	}
	return nil
}

// keepsHost refuses sending a stored credential to another host than the one
// it was entered for.
func keepsHost(row dbgen.AiProvider, spec ProviderSpec) error {
	_, was := hostOf(row.BaseUrl)
	_, now := hostOf(spec.BaseURL)
	if len(row.Secret) == 0 || spec.Credential != "" || spec.ClearCredential || was == now {
		return nil
	}
	return plxerr.New(plxerr.PreconditionFailed,
		"the stored credential belongs to %s and is not sent to another host: enter the credential for %s", was, now)
}

// UpdateProvider changes a provider of a scope. Its models have to be tested
// again when it is no longer the same service.
func (s *Service) UpdateProvider(ctx context.Context, sc Scope, id string, spec ProviderSpec) (Provider, error) {
	if err := s.permitted(); err != nil {
		return Provider{}, err
	}
	if err := s.check(sc, &spec); err != nil {
		return Provider{}, err
	}
	organizations, err := offered(spec.OfferedTo)
	if err != nil {
		return Provider{}, err
	}
	var out Provider
	err = s.inScope(ctx, sc, func(ctx context.Context, tx pgx.Tx, q *dbgen.Queries) error {
		row, err := owned(ctx, q, sc, id)
		if err != nil {
			return err
		}
		if err := keepsHost(row, spec); err != nil {
			return err
		}
		sealed, hint, err := s.seal(ctx, row.ID, spec.Credential)
		if err != nil {
			return err
		}
		updated, err := q.UpdateAIProvider(ctx, dbgen.UpdateAIProviderParams{
			ID: row.ID, Name: spec.Name, BaseUrl: spec.BaseURL, Enabled: spec.Enabled,
			OfferedToAll: spec.OfferedToAll, OfferedTo: organizations,
			ClearSecret: spec.ClearCredential, Secret: sealed, SecretHint: hint,
		})
		if err != nil {
			return failure(err, "AI provider")
		}
		if spec.BaseURL != row.BaseUrl || sealed != nil || spec.ClearCredential {
			if err := q.ResetAIModelTests(ctx, row.ID); err != nil {
				return failure(err, "AI model")
			}
		}
		out = s.provider(sc, updated)
		return s.record(ctx, tx, sc, audit.AIProviderUpdated, "ai_provider", out.ID, detail(out))
	})
	return out, err
}

// DeleteProvider removes a provider with its models and the choices that
// name them.
func (s *Service) DeleteProvider(ctx context.Context, sc Scope, id string) error {
	return s.inScope(ctx, sc, func(ctx context.Context, tx pgx.Tx, q *dbgen.Queries) error {
		row, err := owned(ctx, q, sc, id)
		if err != nil {
			return err
		}
		if _, err := q.DeleteAIProvider(ctx, row.ID); err != nil {
			return failure(err, "AI provider")
		}
		return s.record(ctx, tx, sc, audit.AIProviderDeleted, "ai_provider", id, "key="+row.Key)
	})
}

// List returns the providers a scope sees, with their models, and the
// choices of models for tasks. Both are bounded by the limits on how many
// there may be.
func (s *Service) List(ctx context.Context, sc Scope) (providers []Provider, choices []Choice, err error) {
	err = s.inScope(ctx, sc, func(ctx context.Context, _ pgx.Tx, q *dbgen.Queries) error {
		rows, err := q.ListAIProviders(ctx, sc.org())
		if err != nil {
			return failure(err, "AI provider")
		}
		all, err := q.ListAIModels(ctx, sc.org())
		if err != nil {
			return failure(err, "AI model")
		}
		models := map[string][]Model{}
		for _, row := range all {
			m, err := modelOf(row)
			if err != nil {
				return err
			}
			models[m.ProviderID] = append(models[m.ProviderID], m)
		}
		for _, row := range rows {
			p := s.provider(sc, row)
			p.Models = models[p.ID]
			providers = append(providers, p)
		}
		choices, err = listChoices(ctx, q, sc)
		return err
	})
	return providers, choices, err
}
