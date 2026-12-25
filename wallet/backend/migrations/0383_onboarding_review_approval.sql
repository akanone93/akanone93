-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Who has approved the review of the data of a customer (W-0022, P2 16): two persons, a
-- reason, once for a review. Rows are only added.
CREATE TABLE onboarding.review_approval (
    cause_id uuid NOT NULL,
    review_id uuid PRIMARY KEY REFERENCES onboarding.data_review (id),
    party_id text NOT NULL CHECK (party_id ~ '^pty_'),
    first_staff text NOT NULL CHECK (first_staff ~ '^stf_'),
    second_staff text NOT NULL CHECK (second_staff ~ '^stf_'),
    reason_code text NOT NULL CHECK (reason_code <> ''),
    at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    CONSTRAINT two_persons CHECK (first_staff <> second_staff)
);
CREATE INDEX review_approval_party ON onboarding.review_approval (party_id, at);
SELECT kit.keep('onboarding.review_approval', 'history');
