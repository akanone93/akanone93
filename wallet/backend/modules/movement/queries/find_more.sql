SELECT charge_codes, charge_amounts, charge_payers, quote_id, approval_id, approval_hash,
    hold_id, note_ref, created_ms, final_ms, state
FROM movement.movement WHERE id = $1
