-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- A date without a calendar stops the file times that need it, with an item (connectors.md
-- §17, CFG-100).

ALTER TABLE connector.open_item
    DROP CONSTRAINT open_item_kind_check,
    DROP CONSTRAINT open_item_check1,
    ADD CONSTRAINT open_item_kind_check CHECK (kind IN ('reference_unknown',
        'message_unreadable', 'contradiction', 'outcome_unknown', 'file_missing', 'file_gap',
        'file_refused', 'file_changed', 'code_unmapped', 'calendar_missing')),
    ADD CONSTRAINT open_item_check1 CHECK (decision IS NULL OR (kind, decision) IN (
        ('reference_unknown', 'match'), ('reference_unknown', 'dismiss'),
        ('message_unreadable', 'repeat'), ('message_unreadable', 'dismiss'),
        ('contradiction', 'keep'), ('contradiction', 'inform_owner'),
        ('outcome_unknown', 'done'), ('outcome_unknown', 'refused'),
        ('outcome_unknown', 'given_up'), ('file_missing', 'wait'), ('file_missing', 'skip'),
        ('file_gap', 'wait'), ('file_gap', 'skip'), ('file_refused', 'ask_again'),
        ('file_refused', 'dismiss'), ('file_changed', 'accept'), ('file_changed', 'dismiss'),
        ('code_unmapped', 'dismiss'), ('calendar_missing', 'dismiss')));
