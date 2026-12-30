-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
UPDATE identity.access SET security_event = 'pin_changed',
    security_event_at = transaction_timestamp() WHERE party_id = $1
