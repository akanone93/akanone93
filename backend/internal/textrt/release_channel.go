// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textrt

import (
	"slices"

	"github.com/nightCode42/plux3/backend/internal/bundle/fbs"
)

// The answers of UserData.
const (
	// UserDataPlux keeps user data with Plux (CHN-016).
	UserDataPlux = "plux"
	// UserDataInstitution keeps it behind the institution's storage delegate
	// (CHN-017).
	UserDataInstitution = "institution"
)

// UserData says who keeps the user data of the app on text channels; empty
// when the app has not chosen (CHN-015).
func (r *Release) UserData() string {
	if r.app.channel == nil {
		return ""
	}
	switch r.app.channel.userData {
	case fbs.UserDataModePlux:
		return UserDataPlux
	case fbs.UserDataModeInstitution:
		return UserDataInstitution
	default:
		return ""
	}
}

// RiskLimit bounds a signed operation on the channel (USSD-025). The amounts
// are decimal strings; MaxAmountUnverifiedSIM is empty when the operation
// does not run without an answer about the SIM.
type RiskLimit struct {
	DataSource, Operation, Currency   string
	MaxAmount, MaxAmountUnverifiedSIM string
	PerDay                            int64
	InAppApproval                     bool
}

// RiskLimits are the signed operations the app lets the channel run. An
// operation that is not among them does not run there.
func (r *Release) RiskLimits() []RiskLimit {
	if r.app.channel == nil {
		return nil
	}
	out := make([]RiskLimit, len(r.app.channel.riskLimits))
	for i, l := range r.app.channel.riskLimits {
		out[i] = RiskLimit{
			DataSource: l.source, Operation: l.operation, Currency: l.currency, MaxAmount: l.maxAmount,
			MaxAmountUnverifiedSIM: l.maxUnverifiedSIM, PerDay: int64(l.perDay), InAppApproval: l.inAppApproval,
		}
	}
	return out
}

// Messaging are the messaging capabilities a plugin declares and the app has
// approved, such as sms (CHN-027); none for a plugin the channel lacks.
func (r *Release) Messaging(plugin string) []string {
	p, ok := r.plugin(plugin)
	if !ok {
		return nil
	}
	return slices.Clone(p.messaging)
}
