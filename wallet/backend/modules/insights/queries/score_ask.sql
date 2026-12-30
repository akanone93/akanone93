-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO insight.score_view (caller, key, content, party_id, consent_no, month, state,
    asked_at, allowed)
VALUES ($1, $2, $3, $4, $5, $6::text::date, 'asked', $7::text::timestamptz, $8)
