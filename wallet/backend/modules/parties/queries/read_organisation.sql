-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT o.legal_name, o.trade_name, o.registration_number, o.legal_form, o.registration_date,
    o.activity_code, o.verified, o.source
FROM party.organisation AS o WHERE o.party_id = $1
LIMIT 1
