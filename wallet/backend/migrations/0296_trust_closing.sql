-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-- A closing ends the relations on both sides: an index for the invitations to a person.

CREATE INDEX trusted_invited_as ON trust.trusted_person (trusted_party_id)
    WHERE state = 'invited';
