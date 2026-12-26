// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package userdata

import "github.com/nightCode42/plux3/backend/internal/ussd/identity/delegate"

// The operations of the contract with a storage delegate.
const (
	DelegateGet    = "get"
	DelegateList   = "list"
	DelegatePut    = "put"
	DelegateDelete = "delete"
	DelegateErase  = "erase"
	DelegateExport = "export"
)

// DelegateOutcome is what an institution says about a write.
type DelegateOutcome string

// The outcomes of a write. The set is closed within a version, because a
// reader that met a new one could not tell whether the record was written.
const (
	// DelegateOK: the record is written, or gone.
	DelegateOK DelegateOutcome = "ok"
	// DelegateConflict: the stored version is not the one the request names.
	DelegateConflict DelegateOutcome = "conflict"
	// DelegateFull: the institution keeps no more for this person.
	DelegateFull DelegateOutcome = "full"
)

// DelegateRequest is the body of every call. A member an operation does not
// use is absent.
type DelegateRequest struct {
	delegate.Unprintable

	V           int            `json:"v"`
	Op          string         `json:"op"`
	ID          string         `json:"id"`
	App         string         `json:"app"`
	Environment string         `json:"environment"`
	Person      DelegatePerson `json:"person"`

	Collection string `json:"collection,omitempty"`
	// Key and Value are pointers because an empty key is a key.
	Key   *string `json:"key,omitempty"`
	Value *string `json:"value,omitempty"`
	// Version is the one a write expects; absent for a new record.
	Version string `json:"version,omitempty"`
	// After is where a list begins, and Cursor where a page of it does.
	After  string `json:"after,omitempty"`
	Cursor string `json:"cursor,omitempty"`
	Limit  int    `json:"limit,omitempty"`
	// MaxBytes is the largest reply Plux reads.
	MaxBytes int64 `json:"maxBytes,omitempty"`
}

// DelegatePerson says whose records a request is about, in one of two ways.
type DelegatePerson struct {
	delegate.Unprintable

	// UserID is the identity the institution gave the person.
	UserID string `json:"userId,omitempty"`
	// MSISDN is the number of a person the institution does not know.
	MSISDN string `json:"msisdn,omitempty"`
}

// DelegateRecord is a record in the reply to a list or an export.
type DelegateRecord struct {
	delegate.Unprintable

	// Collection is there in an export only.
	Collection string `json:"collection,omitempty"`
	Key        string `json:"key"`
	// Value is JSON as text, so that nothing on the way rewrites it.
	Value   string `json:"value"`
	Version string `json:"version"`
}

// DelegateGetReply answers get.
type DelegateGetReply struct {
	delegate.Unprintable

	V       int    `json:"v"`
	Found   bool   `json:"found"`
	Value   string `json:"value,omitempty"`
	Version string `json:"version,omitempty"`
}

// DelegateWriteReply answers put and delete.
type DelegateWriteReply struct {
	V       int             `json:"v"`
	Outcome DelegateOutcome `json:"outcome"`
	// Version is that of the record a put wrote.
	Version string `json:"version,omitempty"`
}

// DelegatePageReply answers list and export.
type DelegatePageReply struct {
	delegate.Unprintable

	V       int              `json:"v"`
	Records []DelegateRecord `json:"records"`
	// Next is the cursor of the following page; absent on the last one.
	Next string `json:"next,omitempty"`
}

// DelegateEraseReply answers erase.
type DelegateEraseReply struct {
	V int `json:"v"`
	// Erased is how many records there were.
	Erased int64 `json:"erased"`
}
