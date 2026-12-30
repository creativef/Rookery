//! Shared data tables: small SQLite tables every agent can read and write
//! through Rookery's tools, and the person can see, edit and export in the
//! Library. One file for tables everyone shares, and one per room for that
//! room's members.
//!
//! Agents read with plain SELECTs (on a read-only connection) and write with
//! table_upsert; they can only ask for rows to be deleted, and the person
//! says yes or no in the Library. Size limits keep a table small, and a value
//! that looks like a key or password is refused.

use std::path::PathBuf;

use rusqlite::{params, types::ValueRef, Connection, OpenFlags};
use serde_json::{json, Value};

use crate::model::App;

/// How long an agent's read may run.
pub const QUERY_TIME: std::time::Duration = std::time::Duration::from_secs(3);
pub const MAX_TABLES: usize = 20;
pub const MAX_COLUMNS: usize = 30;
pub const MAX_ROWS: i64 = 5000;
pub const MAX_CELL: usize = 2000;
pub const MAX_ROWS_PER_CALL: usize = 200;
pub const MAX_FILE: u64 = 20 * 1024 * 1024;
const QUERY_ROWS: usize = 200;

/// Where a table lives.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Scope {
    Global,
    Room(u64),
}

impl Scope {
    fn file(self) -> PathBuf {
        root().join(match self {
            Scope::Global => "global.sqlite".to_string(),
            Scope::Room(id) => format!("room-{id}.sqlite"),
        })
    }
}

thread_local! {
    static TEST_ROOT: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
    /// Bumped on every write, so the Library reads again.
    static GENERATION: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

pub fn generation() -> u64 {
    GENERATION.with(|g| g.get())
}

fn bump() {
    GENERATION.with(|g| g.set(g.get() + 1));
}

#[cfg(test)]
pub fn with_root<T>(root: &std::path::Path, f: impl FnOnce() -> T) -> T {
    TEST_ROOT.with(|r| *r.borrow_mut() = Some(root.to_path_buf()));
    let out = f();
    TEST_ROOT.with(|r| *r.borrow_mut() = None);
    out
}

/// Rookery's own data folder; tests, --try and pictures use a temporary one.
pub fn root() -> PathBuf {
    if let Some(r) = TEST_ROOT.with(|r| r.borrow().clone()) {
        return r;
    }
    if cfg!(test) {
        return std::env::temp_dir().join(format!("rookery-test-tables-{}", std::process::id()));
    }
    if crate::demo_only() {
        return std::env::temp_dir().join("rookery-demo-tables");
    }
    crate::persist::data_dir().join("tables")
}

fn open(scope: Scope) -> Result<Connection, String> {
    let f = scope.file();
    if let Some(d) = f.parent() {
        std::fs::create_dir_all(d).map_err(|e| format!("Couldn't make the tables folder: {e}"))?;
    }
    let c = Connection::open(&f).map_err(|e| format!("Couldn't open the tables: {e}"))?;
    c.execute_batch(
        "CREATE TABLE IF NOT EXISTS _rookery_asks (id INTEGER PRIMARY KEY, agent TEXT NOT NULL, tbl TEXT NOT NULL, ids TEXT NOT NULL, why TEXT NOT NULL, at INTEGER NOT NULL);",
    )
    .map_err(|e| e.to_string())?;
    Ok(c)
}

fn open_read(scope: Scope) -> Result<Connection, String> {
    let f = scope.file();
    if !f.exists() {
        open(scope)?;
    }
    Connection::open_with_flags(&f, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX).map_err(|e| format!("Couldn't open the tables: {e}"))
}

/// "Price list" -> "price_list". Letters, digits and _, starting with a
/// letter, at most 40.
pub fn clean_name(name: &str) -> Result<String, String> {
    let n: String = name.trim().to_lowercase().chars().map(|c| if c.is_whitespace() || c == '-' { '_' } else { c }).collect();
    let ok = !n.is_empty() && n.len() <= 40 && n.chars().next().is_some_and(|c| c.is_ascii_lowercase()) && n.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
    if !ok || n.starts_with("sqlite") || n.starts_with("_rookery") {
        return Err(format!("\"{}\" can't be a name: use letters, digits and _, starting with a letter, at most 40.", name.trim()));
    }
    Ok(n)
}

/// A column name that says it holds a secret.
fn secret_column(n: &str) -> bool {
    ["password", "passwd", "secret", "api_key", "apikey", "token", "private_key", "access_key", "card_number", "cvv", "ssn"].iter().any(|k| n.contains(k))
}

fn tables_in(c: &Connection) -> Vec<String> {
    let mut s = match c.prepare("SELECT name FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%' AND name NOT LIKE '_rookery%' ORDER BY name") {
        Ok(s) => s,
        Err(_) => return Vec::new(),
    };
    s.query_map([], |r| r.get::<_, String>(0)).map(|it| it.flatten().collect()).unwrap_or_default()
}

fn columns_of(c: &Connection, table: &str) -> Vec<String> {
    let mut s = match c.prepare(&format!("PRAGMA table_info(\"{table}\")")) {
        Ok(s) => s,
        Err(_) => return Vec::new(),
    };
    s.query_map([], |r| r.get::<_, String>(1)).map(|it| it.flatten().collect()).unwrap_or_default()
}

fn count(c: &Connection, table: &str) -> i64 {
    c.query_row(&format!("SELECT count(*) FROM \"{table}\""), [], |r| r.get(0)).unwrap_or(0)
}

fn cell_text(v: ValueRef) -> String {
    match v {
        ValueRef::Null => String::new(),
        ValueRef::Integer(i) => i.to_string(),
        ValueRef::Real(f) => {
            let s = format!("{f}");
            s
        }
        ValueRef::Text(t) => String::from_utf8_lossy(t).to_string(),
        ValueRef::Blob(b) => format!("({} bytes)", b.len()),
    }
}

/// A JSON value as what's stored: numbers stay numbers, the rest is text.
fn to_sql(v: &Value) -> rusqlite::types::Value {
    use rusqlite::types::Value as V;
    match v {
        Value::Null => V::Null,
        Value::Bool(b) => V::Integer(*b as i64),
        Value::Number(n) => n.as_i64().map(V::Integer).or_else(|| n.as_f64().map(V::Real)).unwrap_or(V::Null),
        Value::String(s) => V::Text(s.clone()),
        other => V::Text(other.to_string()),
    }
}

/// One table as the Library shows it.
#[derive(Clone, Debug, Default)]
pub struct Sheet {
    pub columns: Vec<String>,
    /// Each row: its id, then the cells in column order (id not repeated).
    pub rows: Vec<(i64, Vec<String>)>,
    pub total: i64,
}

#[derive(Clone, Debug)]
pub struct Ask {
    pub id: i64,
    pub agent: String,
    pub table: String,
    pub ids: Vec<i64>,
    pub why: String,
}

// ------------------------------------------------------------------ reading

pub fn list(scope: Scope) -> Vec<(String, Vec<String>, i64)> {
    let Ok(c) = open_read(scope) else { return Vec::new() };
    tables_in(&c).into_iter().map(|t| (t.clone(), columns_of(&c, &t), count(&c, &t))).collect()
}

pub fn sheet(scope: Scope, table: &str, limit: usize) -> Result<Sheet, String> {
    let c = open_read(scope)?;
    if !tables_in(&c).iter().any(|t| t == table) {
        return Err(format!("There's no table called {table}."));
    }
    let cols: Vec<String> = columns_of(&c, table).into_iter().filter(|c| c != "id").collect();
    let sel = if cols.is_empty() { "id".to_string() } else { format!("id, {}", cols.iter().map(|c| format!("\"{c}\"")).collect::<Vec<_>>().join(", ")) };
    let mut s = c.prepare(&format!("SELECT {sel} FROM \"{table}\" ORDER BY id LIMIT {limit}")).map_err(|e| e.to_string())?;
    let n = cols.len();
    let rows = s
        .query_map([], |r| {
            let id: i64 = r.get(0)?;
            let mut v = Vec::with_capacity(n);
            for k in 0..n {
                v.push(cell_text(r.get_ref(k + 1)?));
            }
            Ok((id, v))
        })
        .map_err(|e| e.to_string())?
        .flatten()
        .collect();
    Ok(Sheet { total: count(&c, table), columns: cols, rows })
}

/// A read-only SELECT: column names and up to `max` rows of cells as text
/// (an empty cell is NULL), and whether there were more. Stopped after a few
/// seconds, like an agent's read.
pub fn query_rows(scope: Scope, sql: &str, max: usize) -> Result<(Vec<String>, Vec<Vec<Option<String>>>, bool), String> {
    let sql = sql.trim().trim_end_matches(';').trim();
    let head = sql.split_whitespace().next().unwrap_or("").to_lowercase();
    if head != "select" && head != "with" {
        return Err("Only a SELECT reads a table. To add or change rows use table_upsert; to remove rows use table_delete.".into());
    }
    if sql.contains(';') {
        return Err("One SELECT at a time.".into());
    }
    let c = open_read(scope)?;
    let mut s = c.prepare(sql).map_err(|e| format!("That query didn't run: {e}"))?;
    if !s.readonly() {
        return Err("Only a SELECT reads a table.".into());
    }
    // A read can still run forever (a recursive WITH with no end), and this
    // runs on the app's own thread: stop it after a few seconds.
    let (stop, stopped) = (c.get_interrupt_handle(), std::sync::mpsc::channel::<()>());
    let (finished, wait) = stopped;
    std::thread::spawn(move || {
        if wait.recv_timeout(QUERY_TIME) == Err(std::sync::mpsc::RecvTimeoutError::Timeout) {
            stop.interrupt();
        }
    });
    let too_long = |e: rusqlite::Error| if e.sqlite_error_code() == Some(rusqlite::ErrorCode::OperationInterrupted) { format!("That query took too long (over {} seconds), so it was stopped. Narrow it, or add a LIMIT.", QUERY_TIME.as_secs()) } else { format!("That query didn't run: {e}") };
    let names: Vec<String> = s.column_names().iter().map(|n| n.to_string()).collect();
    let n = names.len();
    let mut rows = s.query([]).map_err(too_long)?;
    let mut out = Vec::new();
    let mut more = false;
    while let Some(r) = rows.next().map_err(too_long)? {
        if out.len() >= max {
            more = true;
            break;
        }
        out.push((0..n).map(|i| r.get_ref(i).ok().and_then(|v| if matches!(v, ValueRef::Null) { None } else { Some(cell_text(v)) })).collect());
    }
    let _ = finished.send(());
    Ok((names, out, more))
}

/// A read-only SELECT, as a short text table for an agent.
pub fn query(scope: Scope, sql: &str) -> Result<String, String> {
    let (names, rows, more) = query_rows(scope, sql, QUERY_ROWS)?;
    let mut out = vec![names.join("\t")];
    for r in &rows {
        out.push(r.iter().map(|c| c.clone().unwrap_or_default().replace(['\t', '\n'], " ").chars().take(300).collect::<String>()).collect::<Vec<_>>().join("\t"));
    }
    if rows.is_empty() {
        out.push("(no rows)".into());
    }
    if more {
        out.push(format!("(first {QUERY_ROWS} rows only: narrow the query)"));
    }
    Ok(out.join("\n"))
}

pub fn asks(scope: Scope) -> Vec<Ask> {
    let Ok(c) = open(scope) else { return Vec::new() };
    let mut s = match c.prepare("SELECT id, agent, tbl, ids, why FROM _rookery_asks ORDER BY id") {
        Ok(s) => s,
        Err(_) => return Vec::new(),
    };
    s.query_map([], |r| {
        let ids: String = r.get(3)?;
        Ok(Ask { id: r.get(0)?, agent: r.get(1)?, table: r.get(2)?, ids: serde_json::from_str(&ids).unwrap_or_default(), why: r.get(4)? })
    })
    .map(|it| it.flatten().collect())
    .unwrap_or_default()
}

// ------------------------------------------------------------------ writing

/// Add rows, or change them: a row with an "id" (or a match on `key`)
/// changes that row, others are added. Makes the table and any new columns.
/// Returns (added, changed).
pub fn upsert(scope: Scope, table: &str, rows: &[serde_json::Map<String, Value>], key: Option<&str>) -> Result<(usize, usize), String> {
    let table = clean_name(table)?;
    if rows.is_empty() {
        return Err("Give at least one row.".into());
    }
    if rows.len() > MAX_ROWS_PER_CALL {
        return Err(format!("At most {MAX_ROWS_PER_CALL} rows at a time."));
    }
    // names and values first: nothing is written if any is refused
    let mut cols: Vec<String> = Vec::new();
    for r in rows {
        for (k, v) in r {
            let k = clean_name(k)?;
            if secret_column(&k) {
                return Err(format!("A column called {k} would hold a secret. Tables never keep keys, passwords or card numbers."));
            }
            let text = match v {
                Value::String(s) => s.clone(),
                other => other.to_string(),
            };
            if text.chars().count() > MAX_CELL {
                return Err(format!("A value in {k} is longer than {MAX_CELL} characters. Keep long text in a file."));
            }
            if crate::guard::scrub(&text).1 > 0 {
                return Err(format!("A value in {k} looks like a key or token. Tables never keep secrets."));
            }
            if k != "id" && !cols.contains(&k) {
                cols.push(k);
            }
        }
    }
    let key = key.map(clean_name).transpose()?;
    if std::fs::metadata(scope.file()).map(|m| m.len()).unwrap_or(0) > MAX_FILE {
        return Err("The tables here are full (20 MB). Ask the person to clear some out.".into());
    }
    let mut c = open(scope)?;
    let existing = tables_in(&c);
    let fresh = !existing.contains(&table);
    if fresh && existing.len() >= MAX_TABLES {
        return Err(format!("There are already {MAX_TABLES} tables here. Use one of them, or ask the person to remove one."));
    }
    let have = if fresh { vec!["id".to_string()] } else { columns_of(&c, &table) };
    let new: Vec<&String> = cols.iter().filter(|c| !have.contains(c)).collect();
    if have.len() + new.len() > MAX_COLUMNS + 1 {
        return Err(format!("A table has at most {MAX_COLUMNS} columns."));
    }
    // one transaction: a refused row leaves no table, column or row behind
    let tx = c.transaction().map_err(|e| e.to_string())?;
    if fresh {
        tx.execute(&format!("CREATE TABLE \"{table}\" (id INTEGER PRIMARY KEY)"), []).map_err(|e| e.to_string())?;
    }
    for n in new {
        tx.execute(&format!("ALTER TABLE \"{table}\" ADD COLUMN \"{n}\""), []).map_err(|e| e.to_string())?;
    }
    let (mut added, mut changed) = (0, 0);
    for r in rows {
        let mut fields: Vec<(String, rusqlite::types::Value)> = Vec::new();
        for (k, v) in r {
            let k = clean_name(k)?;
            if k != "id" {
                fields.push((k, to_sql(v)));
            }
        }
        // which row it is: its id, or the row whose key matches
        let target: Option<i64> = match (r.get("id").and_then(Value::as_i64), &key) {
            (Some(id), _) => tx.query_row(&format!("SELECT id FROM \"{table}\" WHERE id = ?1"), params![id], |x| x.get(0)).ok(),
            (None, Some(k)) => match r.iter().find(|(n, _)| clean_name(n).ok().as_deref() == Some(k.as_str())) {
                Some((_, v)) => tx.query_row(&format!("SELECT id FROM \"{table}\" WHERE \"{k}\" = ?1 LIMIT 1"), params![to_sql(v)], |x| x.get(0)).ok(),
                None => None,
            },
            _ => None,
        };
        match target {
            Some(id) if !fields.is_empty() => {
                let set = fields.iter().enumerate().map(|(i, (k, _))| format!("\"{k}\" = ?{}", i + 1)).collect::<Vec<_>>().join(", ");
                let mut vals: Vec<rusqlite::types::Value> = fields.iter().map(|f| f.1.clone()).collect();
                vals.push(rusqlite::types::Value::Integer(id));
                tx.execute(&format!("UPDATE \"{table}\" SET {set} WHERE id = ?{}", vals.len()), rusqlite::params_from_iter(vals)).map_err(|e| e.to_string())?;
                changed += 1;
            }
            Some(_) => {}
            None => {
                let n: i64 = tx.query_row(&format!("SELECT count(*) FROM \"{table}\""), [], |x| x.get(0)).unwrap_or(0);
                if n >= MAX_ROWS {
                    return Err(format!("{table} already has {MAX_ROWS} rows, the most a table holds. Nothing was written."));
                }
                if fields.is_empty() {
                    tx.execute(&format!("INSERT INTO \"{table}\" DEFAULT VALUES"), []).map_err(|e| e.to_string())?;
                } else {
                    let names = fields.iter().map(|f| format!("\"{}\"", f.0)).collect::<Vec<_>>().join(", ");
                    let marks = (1..=fields.len()).map(|i| format!("?{i}")).collect::<Vec<_>>().join(", ");
                    tx.execute(&format!("INSERT INTO \"{table}\" ({names}) VALUES ({marks})"), rusqlite::params_from_iter(fields.iter().map(|f| f.1.clone()))).map_err(|e| e.to_string())?;
                }
                added += 1;
            }
        }
    }
    tx.commit().map_err(|e| e.to_string())?;
    bump();
    Ok((added, changed))
}

/// The person changes one cell.
pub fn set_cell(scope: Scope, table: &str, id: i64, column: &str, text: &str) -> Result<(), String> {
    let mut m = serde_json::Map::new();
    m.insert("id".into(), json!(id));
    let v = text.trim().parse::<i64>().map(|n| json!(n)).or_else(|_| text.trim().parse::<f64>().map(|f| json!(f))).unwrap_or_else(|_| json!(text));
    m.insert(column.into(), if text.is_empty() { Value::Null } else { v });
    upsert(scope, table, &[m], None).map(|_| ())
}

pub fn add_row(scope: Scope, table: &str) -> Result<(), String> {
    upsert(scope, table, &[serde_json::Map::new()], None).map(|_| ())
}

/// The person deletes rows (or says yes to an agent's ask).
pub fn delete_rows(scope: Scope, table: &str, ids: &[i64]) -> Result<usize, String> {
    let c = open(scope)?;
    let mut n = 0;
    for id in ids {
        n += c.execute(&format!("DELETE FROM \"{}\" WHERE id = ?1", clean_name(table)?), params![id]).map_err(|e| e.to_string())?;
    }
    bump();
    Ok(n)
}

pub fn drop_table(scope: Scope, table: &str) -> Result<(), String> {
    let t = clean_name(table)?;
    let c = open(scope)?;
    c.execute(&format!("DROP TABLE IF EXISTS \"{t}\""), []).map_err(|e| e.to_string())?;
    c.execute("DELETE FROM _rookery_asks WHERE tbl = ?1", params![t]).map_err(|e| e.to_string())?;
    bump();
    Ok(())
}

/// An agent asks to delete rows: kept until the person answers.
pub fn ask_delete(scope: Scope, agent: &str, table: &str, ids: &[i64], why: &str) -> Result<i64, String> {
    let t = clean_name(table)?;
    if ids.is_empty() || ids.len() > MAX_ROWS_PER_CALL {
        return Err(format!("Name 1 to {MAX_ROWS_PER_CALL} row ids to delete."));
    }
    let c = open(scope)?;
    if !tables_in(&c).contains(&t) {
        return Err(format!("There's no table called {t}."));
    }
    c.execute("INSERT INTO _rookery_asks (agent, tbl, ids, why, at) VALUES (?1, ?2, ?3, ?4, ?5)", params![agent, t, serde_json::to_string(ids).unwrap_or_default(), why.chars().take(300).collect::<String>(), crate::mail::now_secs()])
        .map_err(|e| e.to_string())?;
    bump();
    Ok(c.last_insert_rowid())
}

pub fn answer_ask(scope: Scope, ask: i64, yes: bool) -> Result<usize, String> {
    let Some(a) = asks(scope).into_iter().find(|a| a.id == ask) else { return Err("That request is gone.".into()) };
    let n = if yes { delete_rows(scope, &a.table, &a.ids)? } else { 0 };
    let c = open(scope)?;
    c.execute("DELETE FROM _rookery_asks WHERE id = ?1", params![ask]).map_err(|e| e.to_string())?;
    bump();
    Ok(n)
}

pub fn csv(sheet: &Sheet) -> String {
    let q = |s: &str| if s.contains([',', '"', '\n']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s.to_string() };
    let mut out = String::from("id");
    for c in &sheet.columns {
        out.push(',');
        out.push_str(&q(c));
    }
    out.push('\n');
    for (id, cells) in &sheet.rows {
        out.push_str(&id.to_string());
        for c in cells {
            out.push(',');
            out.push_str(&q(c));
        }
        out.push('\n');
    }
    out
}

// ------------------------------------------------------------------ the tools

pub fn tools() -> Vec<Value> {
    let scope = json!({"type": "string", "enum": ["room", "shared"], "description": "room: the tables of the room you're answering in (the default there); shared: the tables every agent shares (the default elsewhere)"});
    vec![
        json!({
            "name": "table_list",
            "description": "List the data tables you can use: the ones every agent shares, and each room's you're a member of. Name, columns and how many rows. Tables are for small structured facts several agents keep together (prices, leads, a content calendar), not for long text.",
            "inputSchema": {"type": "object", "properties": {}}
        }),
        json!({
            "name": "table_query",
            "description": "Read a table with one SQLite SELECT, like SELECT name, price FROM products WHERE price < 20 ORDER BY price. Read-only; at most 200 rows come back. Every table has an id column.",
            "inputSchema": {"type": "object", "properties": {"sql": {"type": "string"}, "scope": scope}, "required": ["sql"]}
        }),
        json!({
            "name": "table_upsert",
            "description": "Add or change rows (up to 200). Each row is an object of column: value. A row with an id changes that row; with key set, a row whose key column matches an existing row changes it; any other row is added. The table and new columns are made as needed. Never store keys, passwords or card numbers.",
            "inputSchema": {"type": "object", "properties": {
                "table": {"type": "string", "description": "Letters, digits and _, like price_list"},
                "rows": {"type": "array", "items": {"type": "object"}, "maxItems": 200},
                "key": {"type": "string", "description": "A column that names a row (like sku), to change rows by it"},
                "scope": scope
            }, "required": ["table", "rows"]}
        }),
        json!({
            "name": "table_delete",
            "description": "Ask the person to delete rows by their ids. Nothing is deleted until they say yes in Rookery; say why in a few words.",
            "inputSchema": {"type": "object", "properties": {
                "table": {"type": "string"},
                "ids": {"type": "array", "items": {"type": "integer"}, "maxItems": 200},
                "why": {"type": "string"},
                "scope": scope
            }, "required": ["table", "ids", "why"]}
        }),
    ]
}

impl App {
    /// Which tables a call means: the room's when asked (or by default in a
    /// room's work), else the shared ones.
    fn table_scope(&self, agent_id: u64, args: &Value) -> Result<Scope, String> {
        let room = self.job_room(agent_id);
        match args.get("scope").and_then(Value::as_str).map(|s| s.trim().to_lowercase()) {
            Some(s) if s == "shared" || s == "global" => Ok(Scope::Global),
            Some(s) if s == "room" => room.map(Scope::Room).ok_or_else(|| "You aren't answering in a room now, so there are no room tables: use scope shared.".into()),
            _ => Ok(room.map(Scope::Room).unwrap_or(Scope::Global)),
        }
    }

    pub fn table_tool(&mut self, agent_id: u64, tool: &str, args: &Value) -> Result<String, String> {
        let name = self.agent_by_id(agent_id).map(|a| a.name.clone()).unwrap_or_else(|| "An agent".into());
        let s = |k: &str| args.get(k).and_then(Value::as_str).unwrap_or("").trim().to_string();
        match tool {
            "table_list" => {
                let mut out = Vec::new();
                let mut show = |label: String, scope: Scope| {
                    let l = list(scope);
                    if l.is_empty() {
                        out.push(format!("{label}: no tables yet."));
                    } else {
                        out.push(format!("{label}:"));
                        for (t, cols, n) in l {
                            out.push(format!("  {t} ({n} row{}): {}", if n == 1 { "" } else { "s" }, cols.join(", ")));
                        }
                    }
                };
                show("Shared (scope shared)".into(), Scope::Global);
                let rooms: Vec<(u64, String)> = self.channels.iter().filter(|c| !c.archived && c.members.contains(&agent_id)).map(|c| (c.id, c.name.clone())).collect();
                let now = self.job_room(agent_id);
                for (id, n) in rooms {
                    let here = if now == Some(id) { ", the room you're answering in: scope room" } else { "" };
                    show(format!("{n}{here}"), Scope::Room(id));
                }
                Ok(out.join("\n"))
            }
            "table_query" => query(self.table_scope(agent_id, args)?, &s("sql")),
            "table_upsert" => {
                let scope = self.table_scope(agent_id, args)?;
                let rows: Vec<serde_json::Map<String, Value>> = match args.get("rows") {
                    Some(Value::Array(a)) => a.iter().filter_map(|r| r.as_object().cloned()).collect(),
                    Some(Value::String(t)) => serde_json::from_str::<Vec<serde_json::Map<String, Value>>>(t).map_err(|_| "rows must be a list of objects.".to_string())?,
                    _ => return Err("rows must be a list of objects.".into()),
                };
                let key = s("key");
                let (a, c) = upsert(scope, &s("table"), &rows, (!key.is_empty()).then_some(key.as_str()))?;
                Ok(format!("{}: {a} added, {c} changed.", clean_name(&s("table"))?))
            }
            "table_delete" => {
                let scope = self.table_scope(agent_id, args)?;
                let ids: Vec<i64> = args.get("ids").and_then(Value::as_array).map(|a| a.iter().filter_map(|v| v.as_i64().or_else(|| v.as_str().and_then(|t| t.trim().parse().ok()))).collect()).unwrap_or_default();
                let table = clean_name(&s("table"))?;
                ask_delete(scope, &name, &table, &ids, &s("why"))?;
                let n = ids.len();
                let ai = self.agents.iter().position(|a| a.id == agent_id);
                self.notice_to(crate::notify::Kind::Approval, ai, None, format!("{name} asks to delete {n} row{} from {table}", if n == 1 { "" } else { "s" }), "Say yes or no in Library, under Files & tables.");
                Ok(format!("Asked the person to delete {n} row{} from {table}. Nothing is deleted until they say yes; carry on without waiting.", if n == 1 { "" } else { "s" }))
            }
            other => Err(format!("Rookery has no tool called {other}.")),
        }
    }
}

// ------------------------------------------------------------------ the Library page

#[derive(Default)]
struct View {
    open: Option<(Scope, String)>,
    sheet: Option<Sheet>,
    seen: u64,
    edits: std::collections::HashMap<(i64, usize), String>,
    confirm: Option<String>,
    error: Option<String>,
}

thread_local! {
    static VIEW: std::cell::RefCell<View> = std::cell::RefCell::new(View::default());
}

pub fn page(ui: &mut egui::Ui, app: &mut App) {
    use crate::theme::*;
    use crate::widgets::*;
    use egui::RichText;
    crate::library::shelf_title(ui, "Tables", "Small tables your agents keep together: prices, leads, a content plan.", "Agents read them with SELECTs and add or change rows. To delete a row, they ask you here first.");
    let mut scopes: Vec<(Scope, String)> = vec![(Scope::Global, "Shared by every agent".into())];
    scopes.extend(app.channels.iter().filter(|c| !c.archived).map(|c| (Scope::Room(c.id), c.name.clone())));
    let mut any = false;
    let mut open_now: Option<(Scope, String)> = None;
    let mut answer: Option<(Scope, i64, bool)> = None;
    for (scope, label) in &scopes {
        let tables = list(*scope);
        let asks = asks(*scope);
        if tables.is_empty() && asks.is_empty() {
            continue;
        }
        any = true;
        section_label(ui, &format!("{label} \u{b7} {}", tables.len()));
        for a in &asks {
            card_frame(BG_PANEL()).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(format!("{} asks to delete {} row{} from {} ({})", a.agent, a.ids.len(), if a.ids.len() == 1 { "" } else { "s" }, a.table, a.ids.iter().map(|i| format!("#{i}")).collect::<Vec<_>>().join(", "))).color(CREAM()).size(ts(12.5)));
                    if !a.why.is_empty() {
                        ui.label(RichText::new(format!("\u{201c}{}\u{201d}", a.why)).color(FOG()).size(ts(12.0)));
                    }
                });
                ui.horizontal(|ui| {
                    if action(ui, crate::icons::Icon::Cross, "Delete them", CORAL(), true).clicked() {
                        answer = Some((*scope, a.id, true));
                    }
                    if quiet(ui, "Keep them").clicked() {
                        answer = Some((*scope, a.id, false));
                    }
                });
            });
            ui.add_space(4.0);
        }
        for (t, cols, n) in &tables {
            let r = card_frame(BG_PANEL()).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(RichText::new(t).color(CREAM()).size(ts(13.0)).family(strong_family()));
                    ui.label(RichText::new(format!("{n} row{} \u{b7} {}", if *n == 1 { "" } else { "s" }, cols.iter().filter(|c| *c != "id").cloned().collect::<Vec<_>>().join(", "))).color(FOG()).size(ts(12.0)));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if quiet(ui, "Open").clicked() {
                            open_now = Some((*scope, t.clone()));
                        }
                    });
                });
            });
            crate::work::spot_pub(format!("table:{t}"), r.response.rect);
            ui.add_space(4.0);
        }
        ui.add_space(6.0);
    }
    if !any {
        empty_state(ui, "No tables yet. Ask an agent to keep something in one: \"keep our prices in a table\".");
    }
    if let Some((scope, id, yes)) = answer {
        match answer_ask(scope, id, yes) {
            Ok(n) if yes => app.say(format!("Deleted {n} row{}", if n == 1 { "" } else { "s" })),
            Ok(_) => app.say("Kept them"),
            Err(e) => app.say(e),
        }
    }
    if let Some(o) = open_now {
        VIEW.with(|v| {
            let mut v = v.borrow_mut();
            *v = View { open: Some(o), ..Default::default() };
        });
    }
    grid(ui, app);
}

/// Open a table in the Library (pictures).
pub fn show_table(scope: Scope, table: &str) {
    VIEW.with(|v| *v.borrow_mut() = View { open: Some((scope, table.to_string())), ..Default::default() });
}

fn grid(ui: &mut egui::Ui, app: &mut App) {
    use crate::theme::*;
    use crate::widgets::*;
    use egui::RichText;
    let Some((scope, table)) = VIEW.with(|v| v.borrow().open.clone()) else { return };
    // read again after any write
    let stale = VIEW.with(|v| v.borrow().sheet.is_none() || v.borrow().seen != generation());
    if stale {
        let s = sheet(scope, &table, MAX_ROWS as usize);
        VIEW.with(|v| {
            let mut v = v.borrow_mut();
            v.seen = generation();
            match s {
                Ok(s) => v.sheet = Some(s),
                Err(e) => {
                    v.open = None;
                    v.error = Some(e);
                }
            }
        });
    }
    let Some(sh) = VIEW.with(|v| v.borrow().sheet.clone()) else { return };
    ui.add_space(6.0);
    let mut close = false;
    let mut writes: Vec<(i64, String, String)> = Vec::new();
    let mut remove_row: Option<i64> = None;
    let mut add = false;
    let mut export = false;
    let mut drop = false;
    card_frame(BG_PANEL()).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.label(RichText::new(&table).color(CREAM()).size(ts(15.0)).family(strong_family()));
            ui.label(RichText::new(format!("{} row{}", sh.total, if sh.total == 1 { "" } else { "s" })).color(FOG()).size(ts(12.0)));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if crate::icons::icon_button(ui, crate::icons::Icon::Cross, FOG(), 24.0, "Close the table").clicked() {
                    close = true;
                }
                let confirming = VIEW.with(|v| v.borrow().confirm.as_deref() == Some("table"));
                if confirming {
                    if action(ui, crate::icons::Icon::Cross, "Delete the whole table", CORAL(), true).clicked() {
                        drop = true;
                    }
                    if quiet(ui, "Keep it").clicked() {
                        VIEW.with(|v| v.borrow_mut().confirm = None);
                    }
                } else if quiet(ui, "Delete table").clicked() {
                    VIEW.with(|v| v.borrow_mut().confirm = Some("table".into()));
                }
                if quiet(ui, "Export CSV").clicked() {
                    export = true;
                }
                if quiet(ui, "Add a row").clicked() {
                    add = true;
                }
            });
        });
        ui.add_space(6.0);
        egui::ScrollArea::both().id_salt(("table_grid", table.as_str())).max_height(420.0).auto_shrink([false, true]).show(ui, |ui| {
            egui::Grid::new(("table_cells", table.as_str())).striped(true).spacing(egui::vec2(10.0, 4.0)).show(ui, |ui| {
                ui.label(RichText::new("id").color(DIM()).size(ts(11.5)));
                for c in &sh.columns {
                    ui.label(RichText::new(c).color(FOG()).size(ts(12.0)).strong());
                }
                ui.label("");
                ui.end_row();
                // each column as wide as its longest value, within reason
                let widths: Vec<f32> = (0..sh.columns.len())
                    .map(|k| {
                        let longest = sh.rows.iter().map(|r| r.1[k].chars().count()).chain(std::iter::once(sh.columns[k].len())).max().unwrap_or(4);
                        (longest as f32 * ts(12.5) * 0.55 + 18.0).clamp(70.0, 280.0)
                    })
                    .collect();
                for (id, cells) in &sh.rows {
                    ui.label(RichText::new(id.to_string()).color(DIM()).size(ts(11.5)));
                    for (k, cell) in cells.iter().enumerate() {
                        let mut text = VIEW.with(|v| v.borrow().edits.get(&(*id, k)).cloned()).unwrap_or_else(|| cell.clone());
                        let r = add_named_text(ui, egui::TextEdit::singleline(&mut text).desired_width(widths[k]).min_size(egui::vec2(widths[k], 0.0)).font(text_font(12.5)), &format!("{} of row {id}", sh.columns[k]));
                        if r.changed() {
                            VIEW.with(|v| v.borrow_mut().edits.insert((*id, k), text.clone()));
                        }
                        if r.lost_focus() {
                            if let Some(t) = VIEW.with(|v| v.borrow_mut().edits.remove(&(*id, k))) {
                                if t != *cell {
                                    writes.push((*id, sh.columns[k].clone(), t));
                                }
                            }
                        }
                    }
                    let key = format!("row:{id}");
                    let confirming = VIEW.with(|v| v.borrow().confirm.as_deref() == Some(key.as_str()));
                    ui.horizontal(|ui| {
                        if confirming {
                            if quiet(ui, "Delete").clicked() {
                                remove_row = Some(*id);
                            }
                            if quiet(ui, "Keep").clicked() {
                                VIEW.with(|v| v.borrow_mut().confirm = None);
                            }
                        } else if crate::icons::icon_button(ui, crate::icons::Icon::Cross, FOG(), 18.0, &format!("Delete row {id}")).clicked() {
                            VIEW.with(|v| v.borrow_mut().confirm = Some(key.clone()));
                        }
                    });
                    ui.end_row();
                }
            });
        });
        if let Some(e) = VIEW.with(|v| v.borrow().error.clone()) {
            ui.label(RichText::new(e).color(CORAL()).size(ts(12.0)));
        }
    });
    for (id, col, t) in writes {
        if let Err(e) = set_cell(scope, &table, id, &col, &t) {
            VIEW.with(|v| v.borrow_mut().error = Some(e));
        }
    }
    if let Some(id) = remove_row {
        let _ = delete_rows(scope, &table, &[id]);
        VIEW.with(|v| v.borrow_mut().confirm = None);
    }
    if add {
        if let Err(e) = add_row(scope, &table) {
            VIEW.with(|v| v.borrow_mut().error = Some(e));
        }
    }
    if export {
        let data = csv(&sh);
        if let Some(path) = rfd::FileDialog::new().set_file_name(format!("{table}.csv")).add_filter("CSV", &["csv"]).save_file() {
            match std::fs::write(&path, data) {
                Ok(()) => app.say(format!("Saved {}", path.display())),
                Err(e) => app.say(format!("Couldn't save: {e}")),
            }
        }
    }
    if drop {
        match drop_table(scope, &table) {
            Ok(()) => app.say(format!("Deleted the table {table}")),
            Err(e) => app.say(e),
        }
        close = true;
    }
    if close {
        VIEW.with(|v| *v.borrow_mut() = View::default());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::*;
    use crate::providers::Provider;

    fn scratch(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("rookery-tables-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    fn row(v: Value) -> serde_json::Map<String, Value> {
        v.as_object().unwrap().clone()
    }

    #[test]
    fn rows_are_added_changed_by_id_or_key_and_read_with_a_select() {
        with_root(&scratch("upsert"), || {
            let (a, c) = upsert(Scope::Global, "Price List", &[row(json!({"sku": "MUG", "price": 18})), row(json!({"sku": "TOTE", "price": 16.5}))], None).unwrap();
            assert_eq!((a, c), (2, 0));
            let (a, c) = upsert(Scope::Global, "price_list", &[row(json!({"sku": "MUG", "price": 19, "note": "holiday"})), row(json!({"sku": "PIN", "price": 4}))], Some("sku")).unwrap();
            assert_eq!((a, c), (1, 1), "MUG changes by its key, PIN is added, note is a new column");
            let out = query(Scope::Global, "SELECT sku, price, note FROM price_list ORDER BY id").unwrap();
            assert_eq!(out, "sku\tprice\tnote\nMUG\t19\tholiday\nTOTE\t16.5\t\nPIN\t4\t");
            upsert(Scope::Global, "price_list", &[row(json!({"id": 2, "price": 17}))], None).unwrap();
            assert!(query(Scope::Global, "select price from price_list where sku = 'TOTE'").unwrap().ends_with("\n17"));
            assert_eq!(list(Scope::Global)[0].2, 3);
            // a room's tables are its own
            assert!(list(Scope::Room(7)).is_empty());
        });
    }

    #[test]
    fn a_query_only_reads() {
        with_root(&scratch("readonly"), || {
            upsert(Scope::Global, "t", &[row(json!({"a": 1}))], None).unwrap();
            for bad in ["DELETE FROM t", "UPDATE t SET a = 2", "DROP TABLE t", "SELECT 1; DROP TABLE t", "INSERT INTO t (a) VALUES (3)", "ATTACH DATABASE '/tmp/x.db' AS x", "PRAGMA writable_schema = 1"] {
                assert!(query(Scope::Global, bad).is_err(), "{bad}");
            }
            assert!(query(Scope::Global, "WITH x AS (SELECT a FROM t) SELECT * FROM x").is_ok());
            assert_eq!(query(Scope::Global, "SELECT count(*) AS n FROM t").unwrap(), "n\n1");
        });
    }

    #[test]
    fn a_query_that_never_ends_is_stopped() {
        // on a query with no end this used to hang (and Rookery with it)
        let done = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let d2 = done.clone();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_secs(10));
            if !d2.load(std::sync::atomic::Ordering::SeqCst) {
                eprintln!("a_query_that_never_ends_is_stopped: still running after 10 s");
                std::process::exit(101);
            }
        });
        with_root(&scratch("forever"), || {
            upsert(Scope::Global, "t", &[row(json!({"a": 1}))], None).unwrap();
            let t = std::time::Instant::now();
            let said = query(Scope::Global, "WITH RECURSIVE c(x) AS (SELECT 1 UNION ALL SELECT x+1 FROM c) SELECT max(x) FROM c").unwrap_err();
            assert!(said.contains("too long"), "{said}");
            assert!(t.elapsed() < std::time::Duration::from_secs(6));
            assert_eq!(query(Scope::Global, "SELECT count(*) AS n FROM t").unwrap(), "n\n1", "the next query runs fine");
        });
        done.store(true, std::sync::atomic::Ordering::SeqCst);
    }

    #[test]
    fn limits_and_secrets_are_refused_and_nothing_is_half_written() {
        with_root(&scratch("limits"), || {
            assert!(upsert(Scope::Global, "keys", &[row(json!({"api_key": "x"}))], None).unwrap_err().contains("secret"));
            assert!(upsert(Scope::Global, "notes", &[row(json!({"a": "fine"})), row(json!({"a": "sk-ant-api03-abcdefghijklmnopqrstuvwxyz0123456789ABCDEFGH"}))], None).unwrap_err().contains("key or token"));
            assert!(list(Scope::Global).is_empty(), "the first row wasn't written either");
            assert!(upsert(Scope::Global, "x", &[row(json!({"a": "y".repeat(MAX_CELL + 1)}))], None).is_err());
            assert!(upsert(Scope::Global, "1bad", &[row(json!({"a": 1}))], None).is_err());
            assert!(upsert(Scope::Global, "_rookery_asks", &[row(json!({"a": 1}))], None).is_err());
            let wide: serde_json::Map<String, Value> = (0..=MAX_COLUMNS).map(|i| (format!("c{i}"), json!(i))).collect();
            assert!(upsert(Scope::Global, "wide", &[wide], None).unwrap_err().contains("columns"));
            for i in 0..MAX_TABLES {
                upsert(Scope::Global, &format!("t{i}"), &[row(json!({"a": 1}))], None).unwrap();
            }
            assert!(upsert(Scope::Global, "one_more", &[row(json!({"a": 1}))], None).unwrap_err().contains("already"));
        });
    }

    #[test]
    fn agents_ask_to_delete_and_only_the_persons_yes_deletes() {
        with_root(&scratch("asks"), || {
            let mut app = App::demo();
            let agent = app.agents[0].id;
            app.agents[0].provider = Provider::Claude;
            let out = app.table_tool(agent, "table_upsert", &json!({"table": "leads", "rows": [{"name": "Ada"}, {"name": "Bo"}], "scope": "shared"})).unwrap();
            assert_eq!(out, "leads: 2 added, 0 changed.");
            let out = app.table_tool(agent, "table_delete", &json!({"table": "leads", "ids": [1], "why": "duplicate", "scope": "shared"})).unwrap();
            assert!(out.contains("Nothing is deleted until they say yes"));
            assert_eq!(list(Scope::Global)[0].2, 2, "still there");
            let a = asks(Scope::Global);
            assert_eq!((a.len(), a[0].ids.clone(), a[0].why.as_str()), (1, vec![1], "duplicate"));
            answer_ask(Scope::Global, a[0].id, false).unwrap();
            assert_eq!(list(Scope::Global)[0].2, 2, "no keeps them");
            app.table_tool(agent, "table_delete", &json!({"table": "leads", "ids": [1], "why": "duplicate", "scope": "shared"})).unwrap();
            let a = asks(Scope::Global);
            assert_eq!(answer_ask(Scope::Global, a[0].id, true).unwrap(), 1);
            assert_eq!(query(Scope::Global, "SELECT name FROM leads").unwrap(), "name\nBo");
            let listed = app.table_tool(agent, "table_list", &json!({})).unwrap();
            assert!(listed.contains("leads (1 row): id, name"), "{listed}");
            assert!(app.table_tool(agent, "table_query", &json!({"sql": "SELECT * FROM leads", "scope": "room"})).is_err(), "no room outside a room's work");
        });
    }

    #[test]
    fn the_tables_are_offered_to_agents_and_csv_quotes_what_it_must() {
        let names: Vec<String> = crate::bridge::tool_list().as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap().to_string()).collect();
        for t in ["table_list", "table_query", "table_upsert", "table_delete"] {
            assert!(names.contains(&t.to_string()), "{t}");
            assert!(crate::mail::AGENT_STARTED_TOOLS.contains(&t), "{t}");
        }
        let s = Sheet { columns: vec!["name".into(), "note".into()], rows: vec![(1, vec!["Ada".into(), "says \"hi\", twice".into()])], total: 1 };
        assert_eq!(csv(&s), "id,name,note\n1,Ada,\"says \"\"hi\"\", twice\"\n");
    }
}
