-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE accounts.link SET status = 'removed' WHERE status = 'limited' AND reason_class = 'closed' AND limited_at < transaction_timestamp() - $1::bigint * interval '1 second' RETURNING jsonb_build_object('party', party_id, 'id', id, 'kind', kind, 'row', row_id)::text
