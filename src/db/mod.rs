pub mod queries;

use mongodb::{Client, Database, IndexModel, options::IndexOptions};
use mongodb::bson::doc;
use tracing::info;

pub async fn init_database(uri: &str, db_name: &str) -> Result<Database, mongodb::error::Error> {
    let client = Client::with_uri_str(uri).await?;
    let db = client.database(db_name);

    // Verify connection
    db.run_command(doc! { "ping": 1 }).await?;
    info!("Connected to MongoDB: {}/{}", uri, db_name);

    // Ensure indexes
    ensure_indexes(&db).await?;

    Ok(db)
}

async fn ensure_indexes(db: &Database) -> Result<(), mongodb::error::Error> {
    let log_entries = db.collection::<mongodb::bson::Document>("log_entries");

    // Timestamp index (descending for recent-first queries)
    log_entries.create_index(
        IndexModel::builder()
            .keys(doc! { "timestamp": -1 })
            .build()
    ).await?;

    // Level index
    log_entries.create_index(
        IndexModel::builder()
            .keys(doc! { "level": 1 })
            .build()
    ).await?;

    // Source index
    log_entries.create_index(
        IndexModel::builder()
            .keys(doc! { "source": 1 })
            .build()
    ).await?;

    // Text index on message for full-text search
    log_entries.create_index(
        IndexModel::builder()
            .keys(doc! { "message": "text" })
            .build()
    ).await?;

    // TTL index on ingested_at for automatic retention cleanup
    // (retention period is configured at application level, TTL set to 30 days as safety net)
    log_entries.create_index(
        IndexModel::builder()
            .keys(doc! { "ingested_at": 1 })
            .options(
                IndexOptions::builder()
                    .expire_after(std::time::Duration::from_secs(30 * 24 * 3600))
                    .build()
            )
            .build()
    ).await?;

    // Analytics snapshots indexes
    let analytics = db.collection::<mongodb::bson::Document>("analytics_snapshots");
    analytics.create_index(
        IndexModel::builder()
            .keys(doc! { "computed_at": -1 })
            .build()
    ).await?;
    analytics.create_index(
        IndexModel::builder()
            .keys(doc! { "source": 1, "computed_at": -1 })
            .build()
    ).await?;

    info!("MongoDB indexes ensured");
    Ok(())
}
