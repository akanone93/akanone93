INSERT INTO connector.registration AS r
    (connector_id, types, document_id, digest, program, gate, version, build_id, rules,
    callback_path, env, simulator, behaviour_hash, report_id, signed_at)
SELECT $1, $2, $3, $4, $5, $6, $7, $8, $9::text::jsonb, $10, n.env, n.simulator,
    n.behaviour_hash, n.report_id, connector.at(n.signed_at)
FROM jsonb_to_record($11::text::jsonb) AS n (env text, simulator boolean, behaviour_hash text,
    report_id uuid, signed_at bigint)
ON CONFLICT (connector_id) DO UPDATE SET types = $2, document_id = $3, digest = $4, program = $5,
    gate = $6, version = $7, build_id = $8, rules = $9::text::jsonb, env = EXCLUDED.env,
    simulator = EXCLUDED.simulator, behaviour_hash = EXCLUDED.behaviour_hash,
    report_id = EXCLUDED.report_id, signed_at = EXCLUDED.signed_at
