-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO pricing.rate_pairs (base, quote) VALUES ($1, $2)
ON CONFLICT (base, quote) DO NOTHING
