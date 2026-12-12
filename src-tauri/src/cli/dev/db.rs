//! `dev db info|check|dump`: the database through a read-only connection.

use super::{data_dir, fail};
use crate::cli::args::Db;
use crate::cli::out::{Out, EXIT_OK};
use serde_json::{json, Map, Value};
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::{Column, Row, SqlitePool, TypeInfo, ValueRef};
use std::path::Path;
use std::time::Duration;

/// Opens `path` read-only; a missing file is an error, never created.
pub async fn open_read_only(path: &Path) -> Result<SqlitePool, String> {
    let options = SqliteConnectOptions::new()
        .filename(path)
        .read_only(true)
        .create_if_missing(false)
        .busy_timeout(Duration::from_secs(5));
    SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(options)
        .await
        .map_err(|e| format!("could not open {} read-only: {}", path.display(), e))
}

/// Which of the `-wal` / `-shm` files next to `path` exist.
pub fn side_files(path: &Path) -> (bool, bool) {
    (side_path(path, "-wal").exists(), side_path(path, "-shm").exists())
}

fn side_path(path: &Path, suffix: &str) -> std::path::PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(suffix);
    name.into()
}

/// Closes `pool` and removes the `-wal` / `-shm` its open left behind. A file that existed
/// before (`before`, from [`side_files`]) is never touched (the app may be running), and a
/// `-wal` that holds data is kept.
pub async fn close_read_only(pool: SqlitePool, path: &Path, before: (bool, bool)) {
    pool.close().await;
    let wal = side_path(path, "-wal");
    if before.0 || std::fs::metadata(&wal).is_ok_and(|m| m.len() > 0) {
        return;
    }
    let _ = std::fs::remove_file(&wal);
    if !before.1 {
        let _ = std::fs::remove_file(side_path(path, "-shm"));
    }
}

pub async fn run(command: Db, out: Out) -> i32 {
    let Some(path) = data_dir().map(|dir| crate::db::database_path(&dir)).filter(|p| p.is_file()) else {
        return fail("there is no database yet in the data folder (see `anix --cli dev paths`)");
    };
    let before = side_files(&path);
    let pool = match open_read_only(&path).await {
        Ok(pool) => pool,
        Err(e) => return fail(&e),
    };
    let result = match command {
        Db::Info => info(&pool, &path).await,
        Db::Check => check(&pool).await,
        Db::Dump { table, limit } => dump(&pool, &table, limit).await,
    };
    close_read_only(pool, &path, before).await;
    match result {
        Ok(value) => {
            out.emit(&value);
            EXIT_OK
        }
        Err(e) => fail(&e),
    }
}

fn quote(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

async fn tables(pool: &SqlitePool) -> Result<Vec<String>, String> {
    sqlx::query("SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%' ORDER BY name")
        .fetch_all(pool)
        .await
        .map(|rows| rows.iter().map(|r| r.get::<String, _>(0)).collect())
        .map_err(|e| e.to_string())
}

async fn info(pool: &SqlitePool, path: &Path) -> Result<Value, String> {
    let mut counts = Map::new();
    for table in tables(pool).await? {
        let count: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!("SELECT COUNT(*) FROM {}", quote(&table))))
            .fetch_one(pool)
            .await
            .map_err(|e| e.to_string())?;
        counts.insert(table, json!(count));
    }
    let version: i64 = sqlx::query_scalar("PRAGMA user_version").fetch_one(pool).await.map_err(|e| e.to_string())?;
    Ok(json!({
        "path": path,
        "size_bytes": std::fs::metadata(path).map(|m| m.len()).unwrap_or(0),
        "user_version": version,
        "tables": counts,
    }))
}

async fn check(pool: &SqlitePool) -> Result<Value, String> {
    let rows: Vec<String> = sqlx::query_scalar("PRAGMA integrity_check").fetch_all(pool).await.map_err(|e| e.to_string())?;
    Ok(json!({ "integrity_check": rows.join("; ") }))
}

async fn dump(pool: &SqlitePool, table: &str, limit: usize) -> Result<Value, String> {
    // Audited: the name must be one of the database's own tables; it is never taken as SQL.
    if !tables(pool).await?.iter().any(|t| t == table) {
        return Err(format!("no table named '{}'", table));
    }
    let rows = sqlx::query(sqlx::AssertSqlSafe(format!("SELECT * FROM {} LIMIT ?1", quote(table))))
        .bind(limit as i64)
        .fetch_all(pool)
        .await
        .map_err(|e| e.to_string())?;
    Ok(json!({ "table": table, "rows": rows.iter().map(row_json).collect::<Vec<_>>() }))
}

fn row_json(row: &sqlx::sqlite::SqliteRow) -> Value {
    let mut map = Map::new();
    for (index, column) in row.columns().iter().enumerate() {
        let raw = row.try_get_raw(index);
        let value = match raw {
            Err(_) => Value::Null,
            Ok(raw) if raw.is_null() => Value::Null,
            Ok(_) => match column.type_info().name() {
                "INTEGER" | "BOOLEAN" | "INT8" => row.try_get::<i64, _>(index).map(Value::from).unwrap_or(Value::Null),
                "REAL" => row.try_get::<f64, _>(index).map(Value::from).unwrap_or(Value::Null),
                "BLOB" => row
                    .try_get::<Vec<u8>, _>(index)
                    .map(|b| Value::from(format!("<blob {} bytes>", b.len())))
                    .unwrap_or(Value::Null),
                _ => row.try_get::<String, _>(index).map(Value::from).unwrap_or(Value::Null),
            },
        };
        map.insert(column.name().to_string(), value);
    }
    Value::Object(map)
}
