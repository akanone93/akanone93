// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package compiler

import (
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema"
)

// moneyFeature is required by a bundle whose data source writes money in
// minor units (DAT-005, ADR-0154): an older runtime would refuse every
// answer with money and send amounts in the other form.
const moneyFeature = "data.money"

// moneyRuntimes lists the runtime each revision of moneyFeature first
// shipped in.
var moneyRuntimes = []string{"0.7.0"}

// checkMoney checks the form of money of a source (DAT-005).
func (u *unit) checkMoney(pl *plugin, s *schema.DataSource, file, ptr string) {
	if s.Money != schema.DataSourceMoneyMinorUnits {
		return
	}
	at := ptr + "/money"
	switch s.Kind {
	case schema.DataSourceKindDatabase, schema.DataSourceKindStatic, schema.DataSourceKindFunction:
		u.report(plxerr.DataSourceConfigInvalid, file, at, "a %s source has no server that writes money; remove `money`", s.Kind)
	default:
	}
	if s.Transaction != nil {
		// The signed summary would show the count of units as the amount.
		u.report(plxerr.DataSourceConfigInvalid, file, at, "a transaction signs the decimal amount; money in minor units excludes it")
	}
	u.useRevision(moneyFeature, moneyRuntimes, 1, vctx{file: file, ptr: at, pl: pl})
}
