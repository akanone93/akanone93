-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE payment.program SET state = 'ended'
WHERE party_id = $1 AND ($2::text IS NULL OR mandate_id = $2) AND state = 'active'
RETURNING mandate_id
