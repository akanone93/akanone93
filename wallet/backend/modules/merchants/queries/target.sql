-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT merchants.target($1::text::jsonb, $2)::text
LIMIT 1
