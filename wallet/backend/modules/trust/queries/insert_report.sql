-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO trust.fraud_report
    (request, party_id, reported_by, entered_by, caller_proved, kind, decide_by)
VALUES ($1, $2, $3, $4, $5, $6, transaction_timestamp() + $7::bigint * interval '1 second')
RETURNING id
