//! Spaces: create, read, list, edit and delete.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use sqlx::types::Json;
use systemprompt_identifiers::{KnowledgeSpaceId, UserId};

use super::KnowledgeRepository;
use super::rows::SpaceRow;
use crate::error::KnowledgeError;
use crate::model::input::check_name;
use crate::model::{KnowledgeSpace, KnowledgeSpaceEdit, NewKnowledgeSpace, PropertySchema};

const SLUG_CONSTRAINT: &str = "knowledge_spaces_slug_key";

impl KnowledgeRepository {
    pub async fn insert_space(
        &self,
        space: &NewKnowledgeSpace,
        owner: &UserId,
    ) -> Result<KnowledgeSpace, KnowledgeError> {
        space.check()?;
        let id = KnowledgeSpaceId::generate();
        let row = sqlx::query_as!(
            SpaceRow,
            r#"INSERT INTO knowledge_spaces (id, slug, name, default_lang, langs, property_schema, created_by)
               VALUES ($1, $2, $3, $4, $5, $6, $7)
               RETURNING id AS "id: KnowledgeSpaceId", slug, name, default_lang, langs, property_schema AS "property_schema: Json<PropertySchema>", created_by AS "created_by: UserId", created_at, updated_at"#,
            id as _,
            space.slug,
            space.name,
            space.default_lang,
            space.langs.as_slice(),
            Json(&space.properties) as _,
            owner as _
        )
        .fetch_one(&*self.write)
        .await
        .map_err(|error| slug_taken(error, &space.slug))?;
        Ok(KnowledgeSpace::from(row))
    }

    pub async fn find_space(
        &self,
        space: &KnowledgeSpaceId,
    ) -> Result<Option<KnowledgeSpace>, KnowledgeError> {
        let row = sqlx::query_as!(
            SpaceRow,
            r#"SELECT id AS "id: KnowledgeSpaceId", slug, name, default_lang, langs, property_schema AS "property_schema: Json<PropertySchema>", created_by AS "created_by: UserId", created_at, updated_at FROM knowledge_spaces WHERE id = $1"#,
            space as _
        )
        .fetch_optional(&*self.read)
        .await?;
        Ok(row.map(KnowledgeSpace::from))
    }

    pub async fn find_space_by_slug(
        &self,
        slug: &str,
    ) -> Result<Option<KnowledgeSpace>, KnowledgeError> {
        let row = sqlx::query_as!(
            SpaceRow,
            r#"SELECT id AS "id: KnowledgeSpaceId", slug, name, default_lang, langs, property_schema AS "property_schema: Json<PropertySchema>", created_by AS "created_by: UserId", created_at, updated_at FROM knowledge_spaces WHERE slug = $1"#,
            slug
        )
        .fetch_optional(&*self.read)
        .await?;
        Ok(row.map(KnowledgeSpace::from))
    }

    pub async fn list_spaces(&self) -> Result<Vec<KnowledgeSpace>, KnowledgeError> {
        let rows = sqlx::query_as!(
            SpaceRow,
            r#"SELECT id AS "id: KnowledgeSpaceId", slug, name, default_lang, langs, property_schema AS "property_schema: Json<PropertySchema>", created_by AS "created_by: UserId", created_at, updated_at FROM knowledge_spaces ORDER BY name, id"#
        )
        .fetch_all(&*self.read)
        .await?;
        Ok(rows.into_iter().map(KnowledgeSpace::from).collect())
    }

    pub async fn update_space(
        &self,
        space: &KnowledgeSpaceId,
        edit: &KnowledgeSpaceEdit,
    ) -> Result<Option<KnowledgeSpace>, KnowledgeError> {
        check_name(&edit.name)?;
        let row = sqlx::query_as!(
            SpaceRow,
            r#"UPDATE knowledge_spaces SET name = $2, property_schema = $3, updated_at = CURRENT_TIMESTAMP
                WHERE id = $1
               RETURNING id AS "id: KnowledgeSpaceId", slug, name, default_lang, langs, property_schema AS "property_schema: Json<PropertySchema>", created_by AS "created_by: UserId", created_at, updated_at"#,
            space as _,
            edit.name,
            Json(&edit.properties) as _
        )
        .fetch_optional(&*self.write)
        .await?;
        Ok(row.map(KnowledgeSpace::from))
    }

    pub async fn delete_space(&self, space: &KnowledgeSpaceId) -> Result<bool, KnowledgeError> {
        let removed = sqlx::query!("DELETE FROM knowledge_spaces WHERE id = $1", space as _)
            .execute(&*self.write)
            .await?
            .rows_affected();
        Ok(removed > 0)
    }
}

// Why: a taken slug is the caller's input, not a store failure.
fn slug_taken(error: sqlx::Error, slug: &str) -> KnowledgeError {
    match &error {
        sqlx::Error::Database(db) if db.constraint() == Some(SLUG_CONSTRAINT) => {
            KnowledgeError::SpaceSlugTaken {
                slug: slug.to_owned(),
            }
        },
        _ => KnowledgeError::Database(error),
    }
}
