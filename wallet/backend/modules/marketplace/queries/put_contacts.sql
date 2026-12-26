-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE market.partner SET incident_contacts_ref = $2, complaint_channel_ref = $3,
    opening_hours = $4,
    contact_ref = $5
WHERE id = $1 AND state <> 'ended'
