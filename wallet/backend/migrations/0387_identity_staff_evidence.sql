-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- The signatures of two members of staff are kept with what they signed for, so that the PIN
-- service checks them itself at the completion (IDN-101, IDN-102, W-0022 P1 8).
ALTER TABLE identity.recovery_confirmation
    DROP CONSTRAINT recovery_confirmation_check1,
    ADD CONSTRAINT recovery_confirmation_outlet CHECK ((kind = 'agent') = (outlet IS NOT NULL)),
    ADD CONSTRAINT recovery_confirmation_proof CHECK (evidence IS NOT NULL);
ALTER TABLE identity.recovery_review
    ADD COLUMN evidence bytea NOT NULL CHECK (octet_length(evidence) BETWEEN 1 AND 16384);
