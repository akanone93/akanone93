-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE cards.card AS c SET (connector, processor_ref, last_four, scheme, expiry_month, state,
    block_reason, frozen_by, tracking_state, tracking_ref, replaced_by_id, activation_failures,
    fee_state, reminded, processor_position, state_unsent, controls_unsent, sent_ms,
    activated_ms, closed_ms) = (SELECT n.connector, n.processor_ref, n.last_four, n.scheme,
    n.expiry_month, n.state, n.block_reason, n.frozen_by, n.tracking_state, n.tracking_ref,
    n.replaced_by_id, n.activation_failures, n.fee_state, n.reminded, n.processor_position,
    n.state_unsent, n.controls_unsent, n.sent_ms, n.activated_ms, n.closed_ms
    FROM jsonb_populate_record(c, $2::text::jsonb) AS n)
WHERE c.id = $1
