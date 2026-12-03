-- document_folders.inherit_grants: whether a folder takes the grants of the
-- folders above it. A folder where it is false still holds its own grants,
-- and so do the folders and documents below it, but no grant on a folder
-- above it reaches them. The owner keeps access either way.
--
-- document_folder_grant_chain(folder) is the folders whose grants reach that
-- folder: the folder, then each folder above it, stopping after the nearest
-- one whose inherit_grants is false.
--
-- No backfill: a migration past the files floor is DDL only, because a fresh
-- install stamps it without running it. The default keeps every existing
-- folder inheriting.

ALTER TABLE document_folders
    ADD COLUMN IF NOT EXISTS inherit_grants BOOLEAN NOT NULL DEFAULT true;

CREATE OR REPLACE FUNCTION document_folder_grant_chain(folder UUID)
RETURNS UUID[]
LANGUAGE sql STABLE
AS $$
    SELECT COALESCE(
        (SELECT array_agg(u.folder_id ORDER BY u.ord DESC)
         FROM document_folders f
         CROSS JOIN LATERAL unnest(f.ancestor_ids || f.id) WITH ORDINALITY AS u(folder_id, ord)
         WHERE f.id = folder
           AND u.ord >= COALESCE(
               (SELECT max(v.ord)
                FROM unnest(f.ancestor_ids || f.id) WITH ORDINALITY AS v(folder_id, ord)
                JOIN document_folders a ON a.id = v.folder_id
                WHERE NOT a.inherit_grants),
               1)),
        '{}'::uuid[])
$$;
