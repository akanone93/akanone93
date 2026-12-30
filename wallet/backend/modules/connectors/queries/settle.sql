UPDATE connector.call AS c SET
    state = coalesce(n.state, c.state),
    class = coalesce(n.class, c.class),
    detail = CASE WHEN n.class IS NULL THEN c.detail ELSE n.detail END,
    external_ref = coalesce(c.external_ref, n.external_ref),
    external_code = coalesce(n.external_code, c.external_code),
    reason = coalesce(n.reason, c.reason),
    statement = coalesce(n.statement, c.statement),
    result_evidence = coalesce(n.evidence, c.result_evidence),
    expected_by = coalesce(connector.at(n.expected_by), c.expected_by),
    next_attempt_at = coalesce(connector.at(n.next_attempt_at), c.next_attempt_at),
    next_enquiry_at = connector.at(n.next_enquiry_at),
    enquiries = c.enquiries + n.enquired,
    finished_at = coalesce(c.finished_at, connector.at(n.finished_at)),
    was_accepted = c.was_accepted OR coalesce(n.state = 'accepted', false),
    contradiction = coalesce(c.contradiction, n.contradiction)
FROM jsonb_to_record($2::text::jsonb) AS n (state text, class text, detail text,
    external_ref text, external_code text, reason text, statement text, evidence text,
    expected_by bigint, next_attempt_at bigint, next_enquiry_at bigint, enquired integer,
    finished_at bigint, contradiction text)
WHERE c.id = $1
