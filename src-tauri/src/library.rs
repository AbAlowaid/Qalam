use crate::files::{Files, Grant};
use rusqlite::{Connection, params};
use serde::Serialize;
use std::{
    path::Path,
    sync::{Arc, Mutex},
};
use tauri::{
    Manager, State,
    ipc::{InvokeBody, Request, Response},
};
use uuid::Uuid;

#[derive(Clone)]
pub struct Library(Arc<Mutex<Connection>>);
#[derive(Debug, Serialize)]
pub struct Fault {
    version: u8,
    code: &'static str,
}
const STORAGE: Fault = Fault {
    version: 1,
    code: "storage",
};
const INVALID: Fault = Fault {
    version: 1,
    code: "invalid",
};
type Result<T> = std::result::Result<T, Fault>;

impl Library {
    pub fn open(path: &Path) -> rusqlite::Result<Self> {
        let conn = Connection::open(path)?;
        conn.execute_batch(
            "PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL; PRAGMA secure_delete=ON;",
        )?;
        if conn.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0))? == 0 {
            conn.execute_batch("BEGIN IMMEDIATE;
              CREATE TABLE recent(id INTEGER PRIMARY KEY AUTOINCREMENT, path TEXT UNIQUE NOT NULL, pinned INTEGER DEFAULT 0, used INTEGER NOT NULL, size INTEGER NOT NULL);
              CREATE TABLE recovery(id TEXT PRIMARY KEY, name TEXT NOT NULL, updated INTEGER NOT NULL, data BLOB NOT NULL);
              PRAGMA user_version=1; COMMIT;")?;
        }
        Ok(Self(Arc::new(Mutex::new(conn))))
    }
    async fn run<T: Send + 'static>(
        &self,
        op: impl FnOnce(&mut Connection) -> rusqlite::Result<T> + Send + 'static,
    ) -> Result<T> {
        let db = self.0.clone();
        tauri::async_runtime::spawn_blocking(move || {
            let mut conn = db.lock().map_err(|_| STORAGE)?;
            op(&mut conn).map_err(|_| STORAGE)
        })
        .await
        .map_err(|_| STORAGE)?
    }
}

#[derive(Serialize)]
pub struct Recent {
    id: i64,
    path: String,
    pinned: bool,
    used: i64,
    size: i64,
}
#[derive(Serialize)]
pub struct Draft {
    id: String,
    name: String,
    updated: i64,
}
#[derive(Serialize)]
pub struct Listing {
    recent: Vec<Recent>,
    drafts: Vec<Draft>,
    version: u8,
}

fn list(conn: &mut Connection) -> rusqlite::Result<Listing> {
    let recent = conn
        .prepare("SELECT id,path,pinned,used,size FROM recent ORDER BY pinned DESC,used DESC")?
        .query_map([], |r| {
            Ok(Recent {
                id: r.get(0)?,
                path: crate::files::display_path(Path::new(&r.get::<_, String>(1)?)),
                pinned: r.get(2)?,
                used: r.get(3)?,
                size: r.get(4)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    let drafts = conn
        .prepare("SELECT id,name,updated FROM recovery ORDER BY updated DESC")?
        .query_map([], |r| {
            Ok(Draft {
                id: r.get(0)?,
                name: r.get(1)?,
                updated: r.get(2)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(Listing {
        recent,
        drafts,
        version: 1,
    })
}

#[tauri::command]
pub async fn library(db: State<'_, Library>) -> Result<Listing> {
    db.run(list).await
}

#[tauri::command]
pub async fn remember(db: State<'_, Library>, files: State<'_, Files>, id: String) -> Result<i64> {
    let path = files.path(&id).map_err(|_| INVALID)?;
    let size = tauri::async_runtime::spawn_blocking({
        let path = path.clone();
        move || path.metadata().map(|m| m.len() as i64).unwrap_or(0)
    })
    .await
    .map_err(|_| STORAGE)?;
    db.run(move |conn| {
        let tx = conn.transaction()?;
        let key = tx.query_row(
            "INSERT INTO recent(path,used,size) VALUES(?1,CAST(unixepoch('subsec')*1000 AS INTEGER),?2)
             ON CONFLICT(path) DO UPDATE SET used=excluded.used,size=excluded.size RETURNING id",
            params![path.to_string_lossy(), size],
            |r| r.get(0),
        )?;
        tx.execute(
            "DELETE FROM recent WHERE pinned=0 AND id NOT IN
             (SELECT id FROM recent WHERE pinned=0 ORDER BY used DESC LIMIT 50)",
            [],
        )?;
        tx.commit()?;
        Ok(key)
    }).await
}

#[tauri::command]
pub async fn recent_file(app: tauri::AppHandle, db: State<'_, Library>, key: i64) -> Result<Grant> {
    let path: String = db
        .run(move |conn| conn.query_row("SELECT path FROM recent WHERE id=?", [key], |r| r.get(0)))
        .await?;
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<Files>().grant(path.into()).map_err(|_| Fault {
            version: 1,
            code: "missing",
        })
    })
    .await
    .map_err(|_| STORAGE)?
}

#[tauri::command]
pub async fn edit_recent(db: State<'_, Library>, key: i64, action: String) -> Result<()> {
    let sql = match action.as_str() {
        "pin" => "UPDATE recent SET pinned=1-pinned WHERE id=?",
        "forget" => "DELETE FROM recent WHERE id=?",
        "clear" => "DELETE FROM recent WHERE ?=0",
        _ => return Err(INVALID),
    };
    db.run(move |conn| conn.execute(sql, [key]).map(|_| ()))
        .await
}

fn store(conn: &mut Connection, id: String, name: String, data: Vec<u8>) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT OR REPLACE INTO recovery VALUES(?,?,CAST(unixepoch('subsec')*1000 AS INTEGER),?)",
        params![id, name, data],
    )?;
    Ok(())
}

#[tauri::command]
pub async fn checkpoint(db: State<'_, Library>, request: Request<'_>) -> Result<()> {
    let header = |key: &str| {
        request
            .headers()
            .get(key)
            .and_then(|v| v.to_str().ok())
            .ok_or(INVALID)
    };
    let id = Uuid::parse_str(header("x-draft")?)
        .map_err(|_| INVALID)?
        .to_string();
    let name = percent_encoding::percent_decode_str(header("x-name")?)
        .decode_utf8()
        .map_err(|_| INVALID)?
        .into_owned();
    let InvokeBody::Raw(bytes) = request.body() else {
        return Err(INVALID);
    };
    if bytes.len() < 6
        || bytes.len() > 512 * 1024 * 1024
        || !bytes.starts_with(b"WRQ1")
        || name.len() > 1024
    {
        return Err(INVALID);
    }
    let data = bytes.clone();
    db.run(move |conn| store(conn, id, name, data)).await
}
#[tauri::command]
pub async fn recover(db: State<'_, Library>, id: String) -> Result<Response> {
    db.run(move |conn| {
        conn.query_row("SELECT data FROM recovery WHERE id=?", [id], |r| {
            r.get::<_, Vec<u8>>(0)
        })
    })
    .await
    .map(Response::new)
}
#[tauri::command]
pub async fn discard(db: State<'_, Library>, id: String) -> Result<()> {
    db.run(move |conn| {
        conn.execute("DELETE FROM recovery WHERE id=?", [id])
            .map(|_| ())
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn recovery_survives_restart_and_replaces_only_its_own_row() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.sqlite");
        {
            let db = Library::open(&path).unwrap();
            let mut conn = db.0.lock().unwrap();
            for id in ["a", "b", "a"] {
                store(&mut conn, id.into(), "تقرير".into(), vec![1, 2]).unwrap();
            }
        }
        let db = Library::open(&path).unwrap();
        let rows = list(&mut db.0.lock().unwrap()).unwrap();
        assert_eq!(rows.drafts.len(), 2);
        assert_eq!(rows.drafts[0].name, "تقرير");
    }
}
