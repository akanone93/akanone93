-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Renewal and end of sessions (identity.md §4.2): a confirmation counts once, also between
-- sign-in and unlock, and the lists of sessions and ends are found through indexes.

CREATE TABLE identity.used_confirmation (
    -- A keyed hash of the confirmed content.
    hash bytea PRIMARY KEY CHECK (octet_length(hash) = 32),
    session_id uuid NOT NULL REFERENCES identity.session (id),
    cause_id uuid NOT NULL
);
COMMENT ON TABLE identity.used_confirmation IS 'Confirmations that were used; never their values.';
SELECT kit.keep('identity.used_confirmation', 'history');

CREATE INDEX session_list ON identity.session (party_id, id DESC);
CREATE INDEX ended_recent ON identity.ended (at);
