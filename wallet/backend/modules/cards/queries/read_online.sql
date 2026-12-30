-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT to_jsonb(o)::text FROM cards.online_approval AS o WHERE o.id = $1::text::uuid LIMIT 1
