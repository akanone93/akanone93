-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- The last check of the records of each sender domain. Without a passed check of the last day
-- no email goes out.
CREATE TABLE message.sender_domain (
    provider text PRIMARY KEY,
    passed boolean NOT NULL,
    checked_at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    cause_id uuid NOT NULL
);
SELECT kit.keep('message.sender_domain', 'state');
