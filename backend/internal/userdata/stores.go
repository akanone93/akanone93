// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package userdata

import (
	"errors"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema"
	"github.com/nightCode42/plux3/backend/internal/textrt"
)

// Stores gives a person the store of the mode their app has chosen
// (CHN-015). An app that changes its mode begins with an empty store: nothing
// is moved, and what the other store holds stays there.
type Stores struct {
	hosted    *Hosted
	delegated *Delegated
}

// NewStores returns the choice between the two stores.
func NewStores(hosted *Hosted, delegated *Delegated) (*Stores, error) {
	if hosted == nil || delegated == nil {
		return nil, errors.New("userdata: both stores are required")
	}
	return &Stores{hosted: hosted, delegated: delegated}, nil
}

// For returns the store of a person in the mode of their app. There is no
// default: an app that has not chosen gets PLX-5603.
func (s *Stores) For(mode schema.UserDataMode, scope Scope) (textrt.Store, error) {
	switch mode {
	case schema.UserDataModePlux:
		return s.hosted.For(scope)
	case schema.UserDataModeInstitution:
		return s.delegated.For(scope)
	default:
		return nil, plxerr.New(plxerr.UserDataModeUnset, "the app has not chosen who keeps the user data of its text channels")
	}
}
