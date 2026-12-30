-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT merchants.reading($1, $2::text::jsonb, $3::text::jsonb, $4::text::jsonb)
LIMIT 1
