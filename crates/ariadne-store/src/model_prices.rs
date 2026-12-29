//! The last good fetch of the model prices, replaced as one document (045).

use crate::{Result, Store, now};

impl Store {
    /// The kept document and the time it was fetched.
    pub async fn model_prices(&self) -> Result<Option<(String, String)>> {
        Ok(
            sqlx::query_as("SELECT document, fetched_at FROM model_prices WHERE id = 1")
                .fetch_optional(self.r())
                .await?,
        )
    }

    /// Keep `document` in place of the previous one, and answer the time the
    /// row holds.
    pub async fn put_model_prices(&self, document: &str) -> Result<String> {
        let fetched_at = now();
        sqlx::query(
            "INSERT INTO model_prices (id, document, fetched_at)
             VALUES (1, ?, ?)
             ON CONFLICT (id) DO UPDATE SET document = excluded.document,
                                           fetched_at = excluded.fetched_at",
        )
        .bind(document)
        .bind(&fetched_at)
        .execute(self.w())
        .await?;
        Ok(fetched_at)
    }
}
