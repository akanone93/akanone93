-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE support.attachment SET scan = 'rejected'
WHERE scan = 'uploading' AND started_at <= transaction_timestamp() - interval '24 hours'
RETURNING id
