-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

INSERT INTO lending.loan (id, application_id, offer_version, borrower, party_id, product_code,
    product_version, currency, principal, paid_out, total_cost, monthly_load, payout_target,
    first_due_days, schedule, state, outstanding)
SELECT $2, a.id, o.version, a.borrower, a.party_id, a.product_code, a.product_version,
    a.currency, o.amount_minor, o.paid_out, o.total_cost, $3, a.payout_target,
    o.first_due_days, o.schedule, 'accepted', o.amount_minor
FROM lending.application AS a
    JOIN lending.offer AS o ON o.application_id = a.id AND o.accepted_at IS NOT NULL
WHERE a.id = $1
