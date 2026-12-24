-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-- The update changes nothing; it locks the rows in the order of the currencies.
INSERT INTO pricing.positions (currency)
SELECT k.currency FROM unnest($1::text[]) AS k (currency) ORDER BY k.currency
ON CONFLICT (currency) DO UPDATE SET currency = excluded.currency
