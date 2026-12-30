-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT to_jsonb(c)::text FROM cards.card AS c WHERE c.row_id = ANY ($1) ORDER BY c.row_id FOR UPDATE
