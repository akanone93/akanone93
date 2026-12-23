// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package connections

import (
	"context"
	"crypto/hmac"
	"crypto/sha256"
	"encoding/json"
	"errors"
	"fmt"
	"maps"
	"slices"
	"strconv"

	"github.com/jackc/pgx/v5"

	"github.com/nightCode42/plux3/backend/internal/approval"
	"github.com/nightCode42/plux3/backend/internal/audit"
	"github.com/nightCode42/plux3/backend/internal/auth"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema"
	"github.com/nightCode42/plux3/backend/internal/signing"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
)

// ActionChangeAdapter is what a policy names to guard a change of a
// connection that serves a short code. Pointing it at another host moves the
// traffic as much as a switch does.
const ActionChangeAdapter = "changeAdapter"

// digestKeyName names the installation's key that hides new secrets in the
// content an approval is bound to.
const digestKeyName = "ussd-adapter-approval"

// stored stands for a stored secret while a connection is checked. It is as
// short as any secret an operator issues.
const stored = "x"

// Updated is the result of an update.
type Updated struct {
	// Adapter is the connection as it is now: unchanged while the update
	// waits.
	Adapter Adapter
	// PendingApproval names the approval the update waits for, or is "" when
	// it took effect. The same call does it once the approval is given.
	PendingApproval string
}

// update is a change of a connection about to happen.
type update struct {
	// row is the connection the update was decided on.
	row     dbgen.UssdAdapter
	set     parsed
	enabled bool
	// sealed are the new secrets as they are stored, and digests as an
	// approval is bound to them.
	sealed  map[string]signing.Sealed
	digests map[string][]byte
	// changed names what differs. settings says whether that is more than
	// the name and the region, which carry no traffic elsewhere.
	changed  []string
	settings bool
	// codes are the active codes the connection serves, as a person reads
	// them.
	codes []string
}

// guarded reports whether the update moves the traffic of a code in service.
func (u update) guarded() bool { return u.settings && len(u.codes) > 0 }

// Update replaces what was filled in for a connection; version is the one
// the caller read. The profile stays: another operator is another
// connection. While the connection serves a code in service, a change of
// more than its name and region needs an approval where a policy asks for
// it, as Switch does (USSD-010). It needs ussd.adapters.manage.
func (s *Service) Update(ctx context.Context, p auth.Principal, id string, in Settings, enabled bool, version int64) (Updated, error) {
	if err := p.Authorize(auth.USSDAdaptersManage); err != nil {
		return Updated{}, fmt.Errorf("connections: %w", err)
	}
	uid, err := storage.UUID(id)
	if err != nil {
		return Updated{}, invalidID("connection")
	}
	set, err := parse(in)
	if err != nil {
		return Updated{}, err
	}
	u := update{set: set, enabled: enabled}
	// Both may ask a key service, which is no reason to hold a transaction.
	if u.sealed, err = s.seal(ctx, storage.ID(uid), set.secrets); err != nil {
		return Updated{}, err
	}
	if u.digests, err = s.digests(ctx, storage.ID(uid), set.secrets); err != nil {
		return Updated{}, err
	}
	var out Updated
	err = s.inOrg(ctx, p, func(ctx context.Context, tx pgx.Tx) error {
		// Read without a lock: the approval engine may write in a transaction
		// of its own (approval.Require).
		var err error
		if u.row, err = dbgen.New(tx).GetUssdAdapter(ctx, uid); err != nil {
			return readFailure(err, noAdapter())
		}
		if u.row.Version != version {
			return changedSince(version)
		}
		if out.Adapter, err = s.read(ctx, tx, storage.ID(uid)); err != nil {
			return err
		}
		if err := s.apply(ctx, tx, p, &u); err != nil {
			return err
		}
		out.Adapter, err = s.read(ctx, tx, storage.ID(uid))
		return err
	})
	if request, ok := pending(err); ok {
		out.PendingApproval = request
		return out, nil
	}
	if err != nil {
		return Updated{}, err
	}
	return out, nil
}

// apply checks an update, has it approved where that is needed, and stores
// it. An update that changes nothing does nothing.
func (s *Service) apply(ctx context.Context, tx pgx.Tx, p auth.Principal, u *update) error {
	if err := s.checkUpdate(ctx, tx, u); err != nil || len(u.changed) == 0 {
		return err
	}
	if u.guarded() {
		if err := s.approveUpdate(ctx, tx, p, *u); err != nil {
			return err
		}
	}
	return s.store(ctx, tx, p, *u)
}

// changedSince refuses a change that was decided on an older version.
func changedSince(version int64) error {
	return plxerr.New(plxerr.RevisionConflict, "the connection was changed since version %d; read it again", version)
}

// checkUpdate checks the connection as it would be after an update and fills
// in what the update changes.
func (s *Service) checkUpdate(ctx context.Context, tx pgx.Tx, u *update) error {
	row, set := u.row, u.set
	prof, err := s.profileOf(row.Profile)
	if err != nil {
		return err
	}
	names, err := dbgen.New(tx).ListUssdAdapterSecretNames(ctx, row.ID)
	if err != nil {
		return fmt.Errorf("connections: list the secrets: %w", err)
	}
	secrets := map[string]string{}
	for _, name := range names {
		secrets[name] = stored
	}
	if hasPathSecret(prof) {
		// It was drawn at creation and is as long as this one.
		secrets[fieldPathSecret], _ = drawPathSecret()
	}
	for _, name := range set.removed {
		delete(secrets, name)
	}
	maps.Copy(secrets, set.secrets)
	if err := check(prof, set.values, secrets, set.networks); err != nil {
		return err
	}
	before, err := valuesOf(row)
	if err != nil {
		return err
	}
	u.changed = append(differing(before, set.values), slices.Sorted(maps.Keys(set.secrets))...)
	for _, name := range set.removed {
		if slices.Contains(names, name) {
			u.changed = append(u.changed, name)
		}
	}
	if !slices.Equal(row.AllowedNetworks, set.networks) {
		u.changed = append(u.changed, "allowed networks")
	}
	if row.Enabled != u.enabled {
		u.changed = append(u.changed, "enabled")
	}
	u.settings = len(u.changed) > 0
	if row.Name != set.name {
		u.changed = append(u.changed, "name")
	}
	if row.Region != set.region {
		u.changed = append(u.changed, "region")
	}
	u.codes, err = activeCodes(ctx, tx, row)
	return err
}

// activeCodes lists the codes in service on a connection.
func activeCodes(ctx context.Context, tx pgx.Tx, row dbgen.UssdAdapter) ([]string, error) {
	rows, err := dbgen.New(tx).ListActiveCodesOfAdapter(ctx, row.ID)
	if err != nil {
		return nil, fmt.Errorf("connections: list the codes of the connection: %w", err)
	}
	out := make([]string, len(rows))
	for i, r := range rows {
		out[i] = r.Code + " in " + r.Country
	}
	return out, nil
}

// differing names the fields that differ between two sets of values.
func differing(before, after map[string]string) []string {
	var out []string
	for name, v := range after {
		if old, ok := before[name]; !ok || old != v {
			out = append(out, name)
		}
	}
	for name := range before {
		if _, ok := after[name]; !ok {
			out = append(out, name)
		}
	}
	slices.Sort(out)
	return out
}

// digests hides each new secret behind a keyed hash, for the content an
// approval is bound to. Approvers and the audit log see that content's hash,
// and a password of eight characters would be found from an unkeyed one.
func (s *Service) digests(ctx context.Context, id string, secrets map[string]string) (map[string][]byte, error) {
	if s.o.Approvals == nil || len(secrets) == 0 {
		return nil, nil
	}
	key, err := signing.InstallationKey(ctx, s.o.DB, s.o.Crypter, digestKeyName)
	if err != nil {
		return nil, fmt.Errorf("connections: read the key of the digests: %w", err)
	}
	out := make(map[string][]byte, len(secrets))
	for name, v := range secrets {
		h := hmac.New(sha256.New, key)
		// The binding ends in a name of the profile, which holds no zero byte.
		_, _ = h.Write(append(binding(id, name), 0))
		_, _ = h.Write([]byte(v))
		out[name] = h.Sum(nil)
	}
	return out, nil
}

// approveUpdate asks the approval engine about an update. The approval is
// bound to the version it starts from and to everything it would store, so
// the change that is applied is the one that was approved. The approver sees
// the plain fields before and after, and of the secrets only the names.
func (s *Service) approveUpdate(ctx context.Context, tx pgx.Tx, p auth.Principal, u update) error {
	id := storage.ID(u.row.ID)
	hash, err := approval.HashJSON(struct {
		ID       string            `json:"id"`
		Version  string            `json:"version"`
		Name     string            `json:"name"`
		Region   string            `json:"region"`
		Enabled  bool              `json:"enabled"`
		Values   map[string]string `json:"values"`
		Networks []string          `json:"networks"`
		Secrets  map[string][]byte `json:"secrets"`
		Removed  []string          `json:"removed"`
	}{id, strconv.FormatInt(u.row.Version, 10), u.set.name, u.set.region, u.enabled, u.set.values, texts(u.set.networks), u.digests, u.set.removed})
	if err != nil {
		return fmt.Errorf("connections: %w", err)
	}
	before, err := endOf(u.row)
	if err != nil {
		return err
	}
	after := end{
		ID: id, Name: u.set.name, Profile: u.row.Profile, Enabled: u.enabled, Values: u.set.values, Networks: texts(u.set.networks),
	}
	payload, err := json.Marshal(struct {
		Before  end      `json:"before"`
		After   end      `json:"after"`
		Codes   []string `json:"codes"`
		Changed []string `json:"changed"`
	}{before, after, u.codes, u.changed})
	if err != nil {
		return fmt.Errorf("connections: %w", err)
	}
	return approval.Require(ctx, s.o.Approvals, tx, approval.Artifact{ //nolint:wrapcheck // a refusal for the caller
		Resource: schema.PolicyResourceSecurityConfiguration, OrganizationID: p.OrganizationID,
		Action: ActionChangeAdapter, Subject: "ussdAdapter:" + id, Hash: hash,
		Summary: "the USSD connection " + u.row.Name + " changes while it serves a short code" + fieldsDetail(": ", u.changed),
		Payload: payload, Requester: p.Actor(), RequesterUser: p.UserID,
	})
}

// texts writes values as text.
func texts[T fmt.Stringer](in []T) []string {
	out := make([]string, len(in))
	for i, v := range in {
		out[i] = v.String()
	}
	return out
}

// store writes an update, unless what it was decided on has changed since,
// and audits it.
func (s *Service) store(ctx context.Context, tx pgx.Tx, p auth.Principal, u update) error {
	q := dbgen.New(tx)
	row, err := q.LockUssdAdapter(ctx, u.row.ID)
	if err != nil {
		return readFailure(err, noAdapter())
	}
	if row.Version != u.row.Version {
		return changedSince(u.row.Version)
	}
	// A code may have come into service on the connection since it was read,
	// and the update would then have needed an approval. A switch waits for
	// the lock, so this is the last word.
	codes, err := activeCodes(ctx, tx, row)
	if err != nil {
		return err
	}
	if len(codes) > 0 && !u.guarded() && u.settings {
		return plxerr.New(plxerr.RevisionConflict, "the connection has begun to serve a short code; read it again")
	}
	err = q.UpdateUssdAdapter(ctx, dbgen.UpdateUssdAdapterParams{
		ID: row.ID, Name: u.set.name, Values: u.set.encoded, AllowedNetworks: u.set.networks, Region: u.set.region, Enabled: u.enabled,
		At: storage.Timestamp(s.now()), By: p.Actor().Display,
	})
	if err != nil {
		return storeFailure(err)
	}
	for _, name := range u.set.removed {
		if err := q.DeleteUssdAdapterSecret(ctx, dbgen.DeleteUssdAdapterSecretParams{AdapterID: row.ID, Name: name}); err != nil {
			return fmt.Errorf("connections: remove a secret: %w", err)
		}
	}
	if err := putSecrets(ctx, tx, p.OrganizationID, storage.ID(row.ID), u.sealed); err != nil {
		return err
	}
	return s.audit(ctx, tx, p, audit.USSDAdapterUpdated, targetAdapter, storage.ID(row.ID), "profile "+row.Profile+fieldsDetail("; changed ", u.changed))
}

// pending returns the approval request a refusal names, when the change only
// waits for one.
func pending(err error) (string, bool) {
	var refusal *plxerr.Error
	if !errors.As(err, &refusal) {
		return "", false
	}
	switch refusal.Code {
	case plxerr.ApprovalRequired, plxerr.ApprovalInvalidated, plxerr.ApprovalExpired:
		request := refusal.Details["request"]
		return request, request != ""
	}
	return "", false
}
