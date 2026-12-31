//! The fetches of the model prices: the last attempt, and the last good
//! document, replaced as one (model-prices).

use crate::{KeptModelPrices, Result, Store, now};

impl Store {
    pub async fn model_prices(&self) -> Result<Option<KeptModelPrices>> {
        Ok(sqlx::query_as(
            "SELECT attempted_at, document, fetched_at FROM model_prices WHERE id = 1",
        )
        .fetch_optional(self.r())
        .await?)
    }

    /// Keep that a fetch starts now. The kept document stays.
    pub async fn mark_model_prices_attempt(&self) -> Result<()> {
        sqlx::query(
            "INSERT INTO model_prices (id, attempted_at)
             VALUES (1, ?)
             ON CONFLICT (id) DO UPDATE SET attempted_at = excluded.attempted_at",
        )
        .bind(now())
        .execute(self.w())
        .await?;
        Ok(())
    }

    /// Keep `document` in place of the previous one, and answer the time the
    /// row holds.
    pub async fn put_model_prices(&self, document: &str) -> Result<String> {
        let fetched_at = now();
        sqlx::query(
            "INSERT INTO model_prices (id, attempted_at, document, fetched_at)
             VALUES (1, ?, ?, ?)
             ON CONFLICT (id) DO UPDATE SET document = excluded.document,
                                           fetched_at = excluded.fetched_at",
        )
        .bind(&fetched_at)
        .bind(document)
        .bind(&fetched_at)
        .execute(self.w())
        .await?;
        Ok(fetched_at)
    }
}
