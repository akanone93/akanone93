SELECT c.id FROM connector.call AS c
WHERE c.state IN ('accepted', 'unknown') AND c.next_enquiry_at <= $1
ORDER BY c.next_enquiry_at
LIMIT $2
