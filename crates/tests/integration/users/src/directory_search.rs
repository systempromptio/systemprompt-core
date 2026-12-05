//! People search through `UserRepository::search_active_people`: every
//! word must start a word of a name or id, in any order, accents ignored; an
//! email is matched only as a whole, verified address.

use anyhow::Result;
use systemprompt_identifiers::UserId;
use systemprompt_test_fixtures::test_db_pool;
use systemprompt_users::UserRepository;

async fn found(repo: &UserRepository, query: &str, id: &UserId) -> Result<bool> {
    let users = repo.search_active_people(query, 50).await?;
    Ok(users.iter().any(|user| &user.id == id))
}

async fn matched(repo: &UserRepository, query: &str) -> Result<Vec<UserId>> {
    Ok(repo
        .search_active_people(query, 50)
        .await?
        .into_iter()
        .map(|user| user.id)
        .collect())
}

#[tokio::test]
async fn people_search_matches_words_in_any_order_ignoring_accents() -> Result<()> {
    let db = test_db_pool().await;
    let repo = UserRepository::new(&db);
    let tag = uuid::Uuid::new_v4().simple().to_string();
    let email = format!("andres.molina.{tag}@example.com");
    let user = repo
        .create(
            &format!("amolina_{tag}"),
            &email,
            Some("Andrés Molina Gálvez"),
            Some("Andrés Molina Gálvez"),
        )
        .await?;

    let outcome = async {
        for query in [
            "andres molina",
            "molina andres",
            "Andrés",
            "andres",
            "ANDRÉS",
            "molina gálvez",
            "  galvez   and ",
            &format!("amolina_{tag}"),
            &user.id.as_str()[..8],
        ] {
            anyhow::ensure!(
                found(&repo, query, &user.id).await?,
                "{query:?} should match"
            );
        }
        for query in [
            "andres garcia",
            "olina",
            "andres molina galvez nobody",
            "%molina",
            "example",
        ] {
            anyhow::ensure!(
                !found(&repo, query, &user.id).await?,
                "{query:?} should not match"
            );
        }
        Ok(())
    }
    .await;

    sqlx::query!("DELETE FROM users WHERE id = $1", user.id.as_str())
        .execute(db.pool().as_ref())
        .await?;
    outcome
}

#[tokio::test]
async fn an_email_matches_only_as_a_whole_verified_address() -> Result<()> {
    let db = test_db_pool().await;
    let repo = UserRepository::new(&db);
    let tag = uuid::Uuid::new_v4().simple().to_string();
    let domain = format!("dir-{tag}.example.com");
    let email = format!("carla.reyes@{domain}");
    let user = repo
        .create(&format!("creyes_{tag}"), &email, Some("Carla Reyes"), None)
        .await?;

    let outcome = async {
        let local_part = format!("carla.reyes@{}", &domain[..6]);
        for query in [
            email.as_str(),
            email.to_uppercase().as_str(),
            &format!("@{domain}"),
            &domain,
            &local_part,
            "carla.reyes@",
        ] {
            anyhow::ensure!(
                matched(&repo, query).await?.is_empty(),
                "{query:?} must list nobody while the address is unverified"
            );
        }

        repo.update_email_verified(&user.id, true).await?;
        for query in [
            &format!("@{domain}"),
            &domain,
            &local_part,
            &email[..email.len() - 1],
            &format!("{email}x"),
        ] {
            anyhow::ensure!(
                matched(&repo, query).await?.is_empty(),
                "{query:?} is not the whole address and must list nobody"
            );
        }
        for query in [email.clone(), format!("  {}  ", email.to_uppercase())] {
            anyhow::ensure!(
                matched(&repo, &query).await? == vec![user.id.clone()],
                "{query:?} is the whole verified address and lists exactly its owner"
            );
        }
        Ok(())
    }
    .await;

    sqlx::query!("DELETE FROM users WHERE id = $1", user.id.as_str())
        .execute(db.pool().as_ref())
        .await?;
    outcome
}
