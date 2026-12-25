-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH sent AS (
    UPDATE support.case_outbox SET delivered_at = transaction_timestamp()
    WHERE id = $1 AND delivered_at IS NULL RETURNING complaint_id)
UPDATE support.complaint AS c SET answer_document = coalesce($2, c.answer_document)
FROM sent WHERE c.id = sent.complaint_id
