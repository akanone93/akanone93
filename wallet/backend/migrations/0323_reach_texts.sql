-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- What has been said once: a text that was missing, per day and key (RCH-002), and the notice
-- to a customer that their language is not offered (RCH-007).

CREATE TABLE reach.missing_text (
    day date NOT NULL DEFAULT current_date,
    text_key text NOT NULL CHECK (text_key ~ '^[A-Za-z0-9_./-]{1,100}$'),
    language text NOT NULL CHECK (language ~ '^[a-z]{2,3}(-[A-Za-z0-9]{1,8}){0,4}$'),
    cause_id uuid NOT NULL,
    PRIMARY KEY (day, text_key)
);
SELECT kit.keep('reach.missing_text', 'history');

CREATE TABLE reach.language_notice (
    party_id uuid NOT NULL,
    language text NOT NULL CHECK (language ~ '^[a-z]{2,3}(-[A-Za-z0-9]{1,8}){0,4}$'),
    cause_id uuid NOT NULL,
    PRIMARY KEY (party_id, language)
);
SELECT kit.keep('reach.language_notice', 'passing');
REVOKE UPDATE, DELETE ON reach.language_notice FROM reach_write;
