-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO pricing.reference_rates (day, base, quote, mid)
VALUES ($1::text::date, $2, $3, $4)
ON CONFLICT (day, base, quote) DO NOTHING
