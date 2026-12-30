-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH cases AS (
    UPDATE support.case_outbox SET tried_at = transaction_timestamp() WHERE id = ANY ($1)),
disputes AS (
    UPDATE support.dispute_outbox SET tried_at = transaction_timestamp() WHERE id = ANY ($2))
UPDATE support.dispute_money SET tried_at = transaction_timestamp()
WHERE dispute_id = ANY ($3) AND (state = 'asked' OR (state = 'done' AND confirmed_at IS NULL))
