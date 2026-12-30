-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
UPDATE identity.session SET state = 'ended', end_reason = $2,
    ended_at = transaction_timestamp(), phone = NULL
WHERE id = ANY($1) AND state <> 'ended'
