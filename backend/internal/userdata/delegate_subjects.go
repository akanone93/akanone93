// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package userdata

import (
	"context"
	"encoding/json"
	"errors"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/delegate"
)

// delegatedDocument is a record of an institution as an export shows it.
type delegatedDocument struct {
	EnvironmentID string          `json:"environmentId"`
	Collection    string          `json:"collection"`
	Key           string          `json:"key"`
	Value         json.RawMessage `json:"value"`
	Version       string          `json:"version"`
}

// Export asks every storage delegate of an app for the records of a person
// and returns them as JSON (SEC-162). It asks for no further page once they
// are over the budget in bytes, which the caller sees and refuses.
func (d *Delegated) Export(ctx context.Context, organization, app, user string, budget int64) ([][]byte, error) {
	var out [][]byte
	var used int64
	err := d.each(ctx, organization, app, user, func(x exchange) error {
		request := DelegateRequest{Op: DelegateExport, MaxBytes: x.maxReply()}
		for used <= budget {
			reply, err := x.do(ctx, request)
			if err != nil {
				return err
			}
			documents, next, err := x.documents(reply)
			if err != nil {
				return err
			}
			for _, document := range documents {
				out, used = append(out, document), used+int64(len(document))
			}
			if next == "" {
				return nil
			}
			request.Cursor = next
		}
		return nil
	})
	if err != nil {
		return nil, err
	}
	return out, nil
}

// documents reads a page of an export.
func (x exchange) documents(reply *delegate.Reply) (out [][]byte, next string, err error) {
	records, next, err := page(reply)
	if err != nil {
		return nil, "", err
	}
	for _, r := range records {
		if r.collection == "" {
			reply.Fail("a record of the storage delegate's reply names no collection")
			return nil, "", reply.Err() //nolint:wrapcheck // a coded error that names the delegate
		}
		document, err := json.Marshal(delegatedDocument{EnvironmentID: x.to.EnvironmentID, Collection: r.collection, Key: r.key, Value: r.value, Version: r.version})
		if err != nil {
			return nil, "", errors.New("userdata: a record holds no JSON")
		}
		out = append(out, document)
	}
	return out, next, nil
}

// Erase has every storage delegate of an app delete what it keeps for a
// person and returns how many records that were, also beside an error: a
// delegate that failed does not undo what another one deleted.
func (d *Delegated) Erase(ctx context.Context, organization, app, user string) (int64, error) {
	var total int64
	err := d.each(ctx, organization, app, user, func(x exchange) error {
		reply, err := x.do(ctx, DelegateRequest{Op: DelegateErase})
		if err != nil {
			return err
		}
		n := delegate.Required[int64](reply, "erased")
		if n < 0 {
			reply.Fail("member erased of the storage delegate's reply is negative")
		}
		if err := reply.Err(); err != nil {
			return err //nolint:wrapcheck // a coded error that names the delegate
		}
		total += n
		return nil
	})
	return total, err
}

// each runs f for every storage delegate of an app. It goes on after a
// failure, so that one institution that is down keeps no other from erasing.
func (d *Delegated) each(ctx context.Context, organization, app, user string, f func(exchange) error) error {
	if user == "" {
		return errors.New("userdata: a subject needs an identity")
	}
	delegates, set, err := d.of(ctx, organization, app)
	if err != nil {
		return err
	}
	var failed error
	for _, to := range delegates {
		if to.Transport == nil {
			err = plxerr.New(plxerr.UserDataDelegateFailed, "a storage delegate of the app cannot be reached")
		} else {
			err = f(exchange{to: to, person: DelegatePerson{UserID: user}, set: set})
		}
		if failed == nil {
			failed = err
		}
	}
	return failed
}
