// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textrt

import (
	"context"
	"encoding/json"
	"time"
)

// Host is what a session may reach outside itself. Its calls end with ctx,
// which carries the time budget of the reply (CHN-020).
type Host interface {
	// Call sends the request of a data source through the secure gateway,
	// the only way a text channel reaches an upstream (CHN-019).
	Call(ctx context.Context, c Call) (Response, error)
	// Invoke runs a function of the plugin and returns its output as JSON;
	// functions placed on the device run in fnrunner (CHN-025).
	Invoke(ctx context.Context, i Invocation) (json.RawMessage, error)
	// Store is the user-data store that stands for the storage of a device
	// (CHN-015).
	Store() Store
	// SendSMS sends a template of the plugin (CHN-027).
	SendSMS(ctx context.Context, m TemplateSMS) error
	// VerifyPIN has the institution check a PIN (USSD-020). The secret is
	// used in this call and kept nowhere.
	VerifyPIN(ctx context.Context, secret string) (Identity, error)
	// Approve has the institution check a PIN together with the summary of a
	// transaction (USSD-027).
	Approve(ctx context.Context, t Transaction, secret string) (Approval, error)
	// Emit records a telemetry event, already without sensitive values
	// (CHN-022, ANL-003).
	Emit(ctx context.Context, e Event)
	// Now and NewID are the session's clock and its source of identifiers.
	Now() time.Time
	NewID() string
}

// Call is one request of a data source.
type Call struct {
	// Plugin is the key of the plugin that calls (SEC-080).
	Plugin string
	// DataSource and Operation name the call; Operation is empty for a load.
	DataSource, Operation string
	Method, Path          string
	Header                map[string]string
	Body                  []byte
	// IdempotencyKey is the same for a repeated run of the same step
	// (CHN-014); empty for a call that changes nothing.
	IdempotencyKey string
	// Approval is what Approve returned, for a signed operation.
	Approval *Approval
}

// Response is an upstream's answer.
type Response struct {
	Status int
	Header map[string]string
	Body   []byte
}

// Invocation is a call of a function.
type Invocation struct {
	Plugin, Function string
	Version          uint32
	Input            json.RawMessage
	IdempotencyKey   string
}

// Store keeps the records a device would keep in its own storage, for the
// person of the session (CHN-016 to CHN-018).
type Store interface {
	// Get returns a record; its Version is zero when there is none.
	Get(ctx context.Context, collection, key string) (Record, error)
	// Put writes a record if its stored version is still r.Version, zero for
	// a new one, and returns the new version. A mismatch is PLX-5601.
	Put(ctx context.Context, collection string, r Record) (version int64, err error)
	// Delete removes a record under the same condition; deleting one that is
	// not there succeeds.
	Delete(ctx context.Context, collection, key string, version int64) error
	// List returns the records of a collection in the order of their keys,
	// after the given key, at most limit of them.
	List(ctx context.Context, collection, after string, limit int) ([]Record, error)
}

// Record is a value of the user-data store.
type Record struct {
	Key     string
	Value   json.RawMessage
	Version int64
}

// TemplateSMS names a message to send. It carries no free text.
type TemplateSMS struct {
	Plugin, Template string
	// Params are the values of the template's parameters as JSON.
	Params map[string]json.RawMessage
	// To is another recipient than the person, in E.164; it needs the
	// capability sms.anyRecipient.
	To string
	// Text is the template's message in the session's language.
	Text           string
	IdempotencyKey string
}

// Identity is who the person is after the institution has said so.
type Identity struct {
	// Authenticated says that a PIN was verified in this session.
	Authenticated bool
	// User is the user context as JSON values (CHN-021).
	User map[string]json.RawMessage
}

// Transaction is what a person confirms.
type Transaction struct {
	DataSource, Operation string
	// Summary is the canonical JSON (RFC 8785) of what the person was shown.
	Summary []byte
}

// Approval stands for a confirmed transaction. It holds references, never a
// PIN or a token.
type Approval struct {
	ChallengeID string
	Signature   []byte
	// Shown describes the pages of a content that was confirmed; empty for a
	// transaction.
	Shown []byte
}

// Event is a telemetry event of the runtime's vocabulary (ANL-001).
type Event struct {
	Name       string
	Plugin     string
	Page       string
	Attributes map[string]string
}
