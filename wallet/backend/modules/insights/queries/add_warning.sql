-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO insight.warning (party_id, account_id, sent_on, for_date, consent_no)
VALUES ($1, $2, $3::text::date, $4::text::date, $5)
