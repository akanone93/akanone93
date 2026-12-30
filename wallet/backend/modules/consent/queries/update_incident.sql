-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE consent.incident SET state = $2, categories = $3,
    persons_count = coalesce($4, persons_count), description = coalesce($5, description),
    measures = coalesce($6, measures),
    authority_notified_at = coalesce($7, authority_notified_at),
    customer_text_id = coalesce($8, customer_text_id),
    no_notice_reason = coalesce($9, no_notice_reason), class = $10,
    steps_known = steps_known OR $11, version = version + 1
WHERE id = $1::text::uuid
