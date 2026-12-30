// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package dsr

import (
	"crypto/sha256"

	"github.com/jackc/pgx/v5/pgtype"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/storage"
)

// Kind says what a subject identifier names.
type Kind string

// The kinds of data subject.
const (
	// KindDevice is a device identifier.
	KindDevice Kind = "device"
	// KindUser is a pseudonymous user identifier.
	KindUser Kind = "user"
	// KindEndUser is a person who uses an app over a text channel, by the
	// identity the institution gives them (CHN-018).
	KindEndUser Kind = "end_user"
)

// Subject is who a request concerns, in one organisation.
type Subject struct {
	Kind Kind
	// ID is the device or user identifier, or the end user's identity.
	ID string
	// AppID is the app an end user's identity belongs to; empty for the
	// other kinds.
	AppID string
}

// resolved is a validated subject with the values every store needs.
type resolved struct {
	kind Kind
	// id is the canonical identifier, org the caller's organisation.
	id  pgtype.UUID
	org pgtype.UUID
	// app and user name an end user, who has no id.
	app, user string
	// users are the hashes of an end user's identity, and numbers those of
	// their numbers. They are found before anything is erased.
	users, numbers [][]byte
	// hash identifies the subject in tombstones, requests and audit entries.
	hash []byte
}

// name is the identifier the request gave, for its archive.
func (r resolved) name() string {
	if r.kind == KindEndUser {
		return r.user
	}
	return storage.ID(r.id)
}

// resolve validates a subject and computes its hash within an organisation.
// The hash of an end user needs a key of their app; Service.resolve adds it.
func resolve(organizationID string, s Subject) (resolved, error) {
	switch {
	case s.Kind == KindEndUser:
		return resolveEndUser(organizationID, s)
	case s.Kind != KindDevice && s.Kind != KindUser:
		return resolved{}, plxerr.New(plxerr.InvalidFormat, "the subject kind must be device, user or end user")
	case s.AppID != "":
		return resolved{}, plxerr.New(plxerr.InvalidFormat, "only an end user is named within an app")
	}
	id, err := storage.UUID(s.ID)
	if err != nil {
		return resolved{}, plxerr.New(plxerr.InvalidFormat, "the subject identifier is not a valid identifier")
	}
	org, err := storage.UUID(organizationID)
	if err != nil {
		return resolved{}, plxerr.New(plxerr.InvalidFormat, "the organisation identifier is not valid")
	}
	return resolved{kind: s.Kind, id: id, org: org, hash: subjectHash(org, s.Kind, storage.ID(id))}, nil
}

// resolveEndUser validates an end user.
func resolveEndUser(organizationID string, s Subject) (resolved, error) {
	if s.ID == "" {
		return resolved{}, plxerr.New(plxerr.InvalidFormat, "the end user's identity is missing")
	}
	if _, err := storage.UUID(s.AppID); err != nil {
		return resolved{}, plxerr.New(plxerr.InvalidFormat, "the app identifier of an end user is not valid")
	}
	org, err := storage.UUID(organizationID)
	if err != nil {
		return resolved{}, plxerr.New(plxerr.InvalidFormat, "the organisation identifier is not valid")
	}
	return resolved{kind: s.Kind, org: org, app: s.AppID, user: s.ID}, nil
}

// subjectHash names a subject without its identifier.
func subjectHash(org pgtype.UUID, kind Kind, id string) []byte {
	h := sha256.New()
	for _, part := range []string{"plux-dsr-v1", storage.ID(org), string(kind), id} {
		h.Write([]byte(part))
		h.Write([]byte{0})
	}
	return h.Sum(nil)
}
