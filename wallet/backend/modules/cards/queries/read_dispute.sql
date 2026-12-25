-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT to_jsonb(d)::text FROM cards.dispute AS d WHERE d.id = $1::text::uuid LIMIT 1
