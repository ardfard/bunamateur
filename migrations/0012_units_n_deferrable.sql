-- Make units.n uniqueness deferrable so a reseed can swap unit numbers inside one transaction.
DO $$
DECLARE
    con_name TEXT;
BEGIN
    SELECT c.conname INTO con_name
    FROM pg_constraint c
    JOIN pg_class t ON t.oid = c.conrelid
    JOIN pg_attribute a ON a.attrelid = t.oid AND a.attnum = ANY (c.conkey)
    WHERE t.relname = 'units'
      AND c.contype = 'u'
      AND array_length(c.conkey, 1) = 1
      AND a.attname = 'n';
    IF con_name IS NOT NULL THEN
        EXECUTE format('ALTER TABLE units DROP CONSTRAINT %I', con_name);
    END IF;
END $$;

ALTER TABLE units
    ADD CONSTRAINT units_n_unique UNIQUE (n) DEFERRABLE INITIALLY DEFERRED;
