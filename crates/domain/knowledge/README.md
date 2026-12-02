# systemprompt-knowledge

The knowledge base store: spaces, their document trees, one variant per
language with an append-only revision history, typed properties, and access
grants resolved into a closure that retrieval reads.

- `model`: the wire types of `systemprompt_models::knowledge` and the content hash.
- `properties`: the property schema of a space and the check of a variant's values.
- `language`: language codes and the text-search configuration each indexes with.
- `access`: the inheritance rule (`closure`, `inherited`, `subtree`) and the caller's level.
- `repository`: `KnowledgeRepository`, every read and write of the tables.
- `schema`: the declarative tables and `knowledge_enable_vectors()`, which adds the
  pgvector column only where the extension can be had.
