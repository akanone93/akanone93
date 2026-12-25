-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- A notice stands on the start page of a person until this person has read it (TRS-071).
CREATE TABLE trust.notice_read (
    cause_id uuid NOT NULL,
    party_id uuid NOT NULL,
    notice_id uuid NOT NULL REFERENCES trust.fraud_notice,
    read_at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    PRIMARY KEY (party_id, notice_id));
SELECT kit.keep('trust.notice_read', 'history');
