CREATE TABLE transaction_links (
    incoming_id UUID PRIMARY KEY REFERENCES transactions(id) ON DELETE CASCADE,
    outgoing_id UUID NOT NULL REFERENCES transactions(id) ON DELETE CASCADE,
    is_transfer BOOLEAN NOT NULL,
    CHECK (incoming_id <> outgoing_id)
);

CREATE INDEX transaction_links_outgoing ON transaction_links (outgoing_id);

-- Keep linked amounts and their currency consistent until the link is removed.
CREATE FUNCTION protect_linked_transaction() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    IF (NEW.amount, NEW.currency, NEW.is_pending) IS DISTINCT FROM
       (OLD.amount, OLD.currency, OLD.is_pending)
       AND EXISTS (
           SELECT 1 FROM transaction_links WHERE incoming_id = OLD.id OR outgoing_id = OLD.id
       )
    THEN
        RAISE EXCEPTION 'Remove the transaction link before changing its amount, currency or pending status';
    END IF;
    RETURN NEW;
END;
$$;

CREATE TRIGGER protect_linked_transaction
BEFORE UPDATE OF amount, currency, is_pending ON transactions
FOR EACH ROW EXECUTE FUNCTION protect_linked_transaction();

CREATE VIEW report_transactions AS
SELECT t.*
FROM transactions t
WHERE NOT EXISTS (SELECT 1 FROM transaction_links l WHERE l.incoming_id = t.id)
  AND NOT EXISTS (SELECT 1 FROM transaction_links l WHERE l.outgoing_id = t.id);

-- Include legacy repayments already categorized as outlays and payments linked
-- in History. A payment that satisfies both conditions appears once.
CREATE VIEW outlay_transactions AS
SELECT t.*
FROM transactions t
LEFT JOIN categories c ON c.id = t.category_id
LEFT JOIN categories p ON p.id = c.parent_id
WHERE (c.budget_kind = 'outlay' OR p.budget_kind = 'outlay'
       OR EXISTS (SELECT 1 FROM transaction_links l
                  WHERE NOT l.is_transfer AND (l.incoming_id = t.id OR l.outgoing_id = t.id)))
  AND NOT EXISTS (SELECT 1 FROM transaction_links l
                  WHERE l.is_transfer AND (l.incoming_id = t.id OR l.outgoing_id = t.id));
