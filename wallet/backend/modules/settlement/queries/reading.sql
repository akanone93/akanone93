-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT settlement.reading($1, $2::text::jsonb, $3::text::jsonb)
LIMIT 1
