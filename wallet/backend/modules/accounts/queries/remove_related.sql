-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE accounts.link SET status = 'removed' WHERE relation_ref = $1 AND status <> 'removed' RETURNING jsonb_build_object('party', party_id, 'id', id, 'kind', kind, 'row', row_id)::text
