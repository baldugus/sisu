//! Esquema SQLite e abertura do banco.
//!
//! A versão do esquema fica em `PRAGMA user_version`. Um banco criado pela
//! versão anterior do app (Go, com a tabela `schema_migrations` do
//! golang-migrate) é detectado e recusado sem ser alterado.

use std::path::Path;

use rusqlite::{Connection, OptionalExtension};

use crate::error::{Error, Result};

pub const SCHEMA_VERSION: i64 = 1;

const SCHEMA: &str = r#"
CREATE TABLE semesters (
    number            INTEGER NOT NULL PRIMARY KEY CHECK (number IN (1, 2)),
    -- Número da última chamada quando o semestre foi fechado; NULL = aberto.
    closed_after_call INTEGER DEFAULT NULL
);
INSERT INTO semesters (number) VALUES (1), (2);

CREATE TABLE selections (
    id          INTEGER NOT NULL PRIMARY KEY,
    kind        TEXT    NOT NULL UNIQUE CHECK (kind IN ('approved', 'waitlist')),
    name        TEXT    NOT NULL,
    year        INTEGER NOT NULL,
    institution TEXT    NOT NULL,
    degree      TEXT    NOT NULL
);

CREATE TABLE calls (
    id     INTEGER NOT NULL PRIMARY KEY,
    number INTEGER NOT NULL UNIQUE CHECK (number >= 1),
    status TEXT    NOT NULL CHECK (status IN ('calling', 'done'))
);
CREATE UNIQUE INDEX calls_one_open ON calls (status) WHERE status = 'calling';

CREATE TABLE quotas (
    id   INTEGER NOT NULL PRIMARY KEY,
    name TEXT    NOT NULL UNIQUE
);

CREATE TABLE courses (
    id            INTEGER NOT NULL PRIMARY KEY,
    time_slot     TEXT    NOT NULL CHECK (time_slot IN ('morning', 'evening')),
    quota_id      INTEGER NOT NULL REFERENCES quotas (id) ON DELETE CASCADE,
    seats         INTEGER NOT NULL CHECK (seats >= 0 AND seats % 2 = 0),
    minimum_score INTEGER NOT NULL,
    UNIQUE (time_slot, quota_id)
);

CREATE TABLE candidates (
    id            INTEGER NOT NULL PRIMARY KEY,
    cpf           TEXT    NOT NULL UNIQUE,
    name          TEXT    NOT NULL,
    social_name   TEXT    NOT NULL,
    birthdate     TEXT    NOT NULL,
    sex           TEXT    NOT NULL,
    mother_name   TEXT    NOT NULL,
    address_line  TEXT    NOT NULL,
    address_line2 TEXT    NOT NULL,
    house_number  TEXT    NOT NULL,
    neighborhood  TEXT    NOT NULL,
    municipality  TEXT    NOT NULL,
    state         TEXT    NOT NULL,
    cep           TEXT    NOT NULL,
    email         TEXT    NOT NULL,
    phone1        TEXT    NOT NULL,
    phone2        TEXT    NOT NULL
);

CREATE TABLE registrations (
    id                     INTEGER NOT NULL PRIMARY KEY,
    selection_id           INTEGER NOT NULL REFERENCES selections (id) ON DELETE CASCADE,
    candidate_id           INTEGER NOT NULL REFERENCES candidates (id) ON DELETE CASCADE,
    course_id              INTEGER NOT NULL REFERENCES courses (id) ON DELETE CASCADE,
    enrollment_id          TEXT    NOT NULL,
    option                 INTEGER NOT NULL,
    languages_score        INTEGER NOT NULL,
    humanities_score       INTEGER NOT NULL,
    natural_sciences_score INTEGER NOT NULL,
    mathematics_score      INTEGER NOT NULL,
    essay_score            INTEGER NOT NULL,
    composite_score        INTEGER NOT NULL,
    ranking                INTEGER NOT NULL,
    UNIQUE (selection_id, enrollment_id)
);
CREATE INDEX registrations_course ON registrations (course_id);

-- Tudo o que acontece no ciclo fica aqui, ligado à chamada que o produziu:
-- excluir a chamada desfaz seus efeitos.
CREATE TABLE call_entries (
    call_id         INTEGER NOT NULL REFERENCES calls (id) ON DELETE CASCADE,
    registration_id INTEGER NOT NULL REFERENCES registrations (id) ON DELETE CASCADE,
    kind            TEXT    NOT NULL CHECK (kind IN ('initial', 'waitlist', 'promotion')),
    semester        INTEGER NOT NULL REFERENCES semesters (number),
    outcome         TEXT    NOT NULL CHECK (outcome IN ('pending', 'enrolled', 'absent', 'declined')),
    PRIMARY KEY (call_id, registration_id, kind),
    CHECK (
        (kind = 'promotion' AND semester = 1 AND outcome IN ('pending', 'enrolled', 'declined'))
        OR (kind <> 'promotion' AND outcome IN ('pending', 'enrolled', 'absent'))
    )
);
-- Uma convocação (aprovados ou espera) por inscrição por chamada; o convite
-- de adiantamento pode coexistir com ela na mesma chamada.
CREATE UNIQUE INDEX call_entries_one_base ON call_entries (call_id, registration_id) WHERE kind <> 'promotion';
CREATE INDEX call_entries_registration ON call_entries (registration_id);

-- Onde cada inscrição está agora: a convocação mais recente, ignorando
-- convites de adiantamento não aceitos. Numa mesma chamada o convite aceito
-- vem antes da convocação de origem.
CREATE VIEW registration_placements AS
SELECT registration_id, call_id, call_number, kind, semester, outcome
FROM (
    SELECT ce.registration_id, ce.call_id, c.number AS call_number, ce.kind, ce.semester, ce.outcome,
           ROW_NUMBER() OVER (
               PARTITION BY ce.registration_id
               ORDER BY c.number DESC, CASE ce.kind WHEN 'promotion' THEN 0 ELSE 1 END
           ) AS rn
    FROM call_entries ce
    JOIN calls c ON c.id = ce.call_id
    WHERE ce.kind <> 'promotion' OR ce.outcome = 'enrolled'
)
WHERE rn = 1;
"#;

/// Abre (ou cria) o banco no caminho dado.
pub fn open(path: &Path) -> Result<Connection> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)?;
    }
    let conn = Connection::open(path)?;
    prepare(&conn, Some(path))?;
    Ok(conn)
}

/// Banco em memória (testes).
pub fn open_in_memory() -> Result<Connection> {
    let conn = Connection::open_in_memory()?;
    prepare(&conn, None)?;
    Ok(conn)
}

fn prepare(conn: &Connection, path: Option<&Path>) -> Result<()> {
    conn.pragma_update(None, "foreign_keys", true)?;
    check_version(conn, path)?;
    if version(conn)? == 0 {
        let tx = conn.unchecked_transaction()?;
        tx.execute_batch(SCHEMA)?;
        tx.pragma_update(None, "user_version", SCHEMA_VERSION)?;
        tx.commit()?;
    }
    Ok(())
}

fn version(conn: &Connection) -> Result<i64> {
    Ok(conn.pragma_query_value(None, "user_version", |r| r.get(0))?)
}

/// Verifica se o banco pode ser usado por esta versão: vazio (será criado) ou
/// já no esquema atual.
pub fn check_version(conn: &Connection, path: Option<&Path>) -> Result<()> {
    let v = version(conn)?;
    if v > SCHEMA_VERSION {
        return Err(Error::NewerDatabase(v));
    }
    if v == 0 {
        let tables: i64 = conn.query_row(
            "SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'",
            [],
            |r| r.get(0),
        )?;
        if tables > 0 {
            let legacy = conn
                .query_row(
                    "SELECT name FROM sqlite_master WHERE type = 'table' AND name = 'schema_migrations'",
                    [],
                    |r| r.get::<_, String>(0),
                )
                .optional()?
                .is_some();
            let p = path.map(Path::to_path_buf).unwrap_or_default();
            return Err(if legacy {
                Error::LegacyDatabase(p)
            } else {
                Error::InvalidBackup
            });
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creates_schema_once() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("x/sisu.db");
        drop(open(&path).unwrap());
        let conn = open(&path).unwrap();
        let n: i64 = conn
            .query_row("SELECT count(*) FROM semesters", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 2);
    }

    #[test]
    fn refuses_go_database_without_touching_it() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sisu.db");
        {
            let c = Connection::open(&path).unwrap();
            c.execute_batch("CREATE TABLE schema_migrations (version uint64, dirty bool); CREATE TABLE calls (id INTEGER);")
                .unwrap();
        }
        let before = std::fs::read(&path).unwrap();
        assert!(matches!(open(&path), Err(Error::LegacyDatabase(_))));
        assert_eq!(std::fs::read(&path).unwrap(), before);
    }
}
