-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO market.partner (id, party_id, state, contract_ref, dpa_ref, incident_contacts_ref,
    bank_account_ref, complaint_channel_ref, changed_by, reason_code)
VALUES ($1, $2, 'applied', $3, $4, $5, $6, $7, $8, 'applied')
ON CONFLICT (party_id) WHERE state <> 'ended' DO NOTHING
