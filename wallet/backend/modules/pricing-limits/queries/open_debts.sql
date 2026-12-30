-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-- The update changes nothing; it locks the debts in the order of the parties.
INSERT INTO pricing.debts (party, currency)
SELECT DISTINCT k.party, $2 FROM unnest($1::text[]) AS k (party) ORDER BY k.party
ON CONFLICT (party, currency) DO UPDATE SET party = excluded.party
