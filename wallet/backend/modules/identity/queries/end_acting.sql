-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
UPDATE identity.session SET state = 'ended', end_reason = $3,
    ended_at = transaction_timestamp(), phone = NULL
WHERE acting_for = $1 AND ($2::uuid IS NULL OR party_id = $2) AND state <> 'ended'
