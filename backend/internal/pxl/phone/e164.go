// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package phone

import "strconv"

// E164 returns a valid number, read as IsValid reads it in region, as "+",
// the calling code and the national number without separators. It reports
// false for a number that is not valid. Gateways write numbers in several
// forms, and everything behind them compares one.
func E164(number, region string) (string, bool) {
	code, national, g := parse(number, region)
	if g == nil {
		return "", false
	}
	return "+" + strconv.Itoa(code) + national, true
}
