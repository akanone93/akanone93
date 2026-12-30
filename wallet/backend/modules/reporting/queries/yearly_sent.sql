-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

INSERT INTO report.yearly_statement (party_id, year)
SELECT u.party_id, $2 FROM unnest($1::text[]) AS u(party_id)
ON CONFLICT (year, party_id) DO NOTHING
