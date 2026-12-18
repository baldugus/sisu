//! Operações do SISU sobre o banco. Cada operação que altera dados roda numa
//! transação e devolve um [`Error`] com a mensagem para o usuário.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use rusqlite::{Connection, MAIN_DB, OptionalExtension, Row, Transaction, params};

use crate::allocation;
use crate::csv_import::{self, ParsedSelection};
use crate::db;
use crate::error::{Error, Result};
use crate::model::*;

pub struct Sisu {
    conn: Connection,
    path: Option<PathBuf>,
}

const REG_SELECT: &str = "
SELECT r.id, r.enrollment_id, r.option, r.languages_score, r.humanities_score, r.natural_sciences_score,
       r.mathematics_score, r.essay_score, r.composite_score, r.ranking, s.kind,
       co.id, co.time_slot, q.name, co.seats, co.minimum_score,
       ca.id, ca.cpf, ca.name, ca.social_name, ca.birthdate, ca.sex, ca.mother_name, ca.address_line,
       ca.address_line2, ca.house_number, ca.neighborhood, ca.municipality, ca.state, ca.cep, ca.email,
       ca.phone1, ca.phone2,
       p.call_id, p.call_number, p.kind, p.semester, p.outcome
FROM registrations r
JOIN selections s ON s.id = r.selection_id
JOIN courses co ON co.id = r.course_id
JOIN quotas q ON q.id = co.quota_id
JOIN candidates ca ON ca.id = r.candidate_id
LEFT JOIN registration_placements p ON p.registration_id = r.id
";

const COURSE_SELECT: &str = "
SELECT co.id, co.time_slot, q.name, co.seats, co.minimum_score
FROM courses co JOIN quotas q ON q.id = co.quota_id
";

fn bad_value(column: usize, value: String) -> rusqlite::Error {
    rusqlite::Error::FromSqlConversionFailure(
        column,
        rusqlite::types::Type::Text,
        format!("valor inesperado: {value}").into(),
    )
}

fn enum_col<T>(row: &Row, idx: usize, parse: fn(&str) -> Option<T>) -> rusqlite::Result<T> {
    let s: String = row.get(idx)?;
    parse(&s).ok_or_else(|| bad_value(idx, s))
}

fn map_course(row: &Row, o: usize) -> rusqlite::Result<Course> {
    Ok(Course {
        id: row.get(o)?,
        time_slot: enum_col(row, o + 1, TimeSlot::parse)?,
        quota: row.get(o + 2)?,
        seats: row.get(o + 3)?,
        minimum_score: Score(row.get(o + 4)?),
    })
}

fn map_registration(row: &Row) -> rusqlite::Result<Registration> {
    let placement = match row.get::<_, Option<i64>>(33)? {
        None => None,
        Some(call_id) => Some(Placement {
            call_id,
            call_number: row.get(34)?,
            kind: enum_col(row, 35, EntryKind::parse)?,
            semester: row.get(36)?,
            outcome: enum_col(row, 37, Outcome::parse)?,
        }),
    };
    Ok(Registration {
        id: row.get(0)?,
        enrollment_id: row.get(1)?,
        option: row.get(2)?,
        languages_score: Score(row.get(3)?),
        humanities_score: Score(row.get(4)?),
        natural_sciences_score: Score(row.get(5)?),
        mathematics_score: Score(row.get(6)?),
        essay_score: Score(row.get(7)?),
        composite_score: Score(row.get(8)?),
        ranking: row.get(9)?,
        selection_kind: enum_col(row, 10, SelectionKind::parse)?,
        course: map_course(row, 11)?,
        candidate: Candidate {
            id: row.get(16)?,
            cpf: row.get(17)?,
            name: row.get(18)?,
            social_name: row.get(19)?,
            birthdate: row.get(20)?,
            sex: row.get(21)?,
            mother_name: row.get(22)?,
            address_line: row.get(23)?,
            address_line2: row.get(24)?,
            house_number: row.get(25)?,
            neighborhood: row.get(26)?,
            municipality: row.get(27)?,
            state: row.get(28)?,
            cep: row.get(29)?,
            email: row.get(30)?,
            phone1: row.get(31)?,
            phone2: row.get(32)?,
        },
        placement,
    })
}

fn map_call(row: &Row) -> rusqlite::Result<Call> {
    Ok(Call {
        id: row.get(0)?,
        number: row.get(1)?,
        status: enum_col(row, 2, CallStatus::parse)?,
    })
}

fn map_entry(row: &Row) -> rusqlite::Result<CallEntry> {
    Ok(CallEntry {
        call_id: row.get(0)?,
        call_number: row.get(1)?,
        registration_id: row.get(2)?,
        kind: enum_col(row, 3, EntryKind::parse)?,
        semester: row.get(4)?,
        outcome: enum_col(row, 5, Outcome::parse)?,
    })
}

const ENTRY_SELECT: &str = "
SELECT ce.call_id, c.number, ce.registration_id, ce.kind, ce.semester, ce.outcome
FROM call_entries ce JOIN calls c ON c.id = ce.call_id
";

fn check_semester(n: i64) -> Result<()> {
    if n == 1 || n == 2 {
        Ok(())
    } else {
        Err(Error::InvalidSemester)
    }
}

// Consultas que servem tanto à conexão quanto a uma transação.
fn q_registrations(
    conn: &Connection,
    filter: &str,
    params: impl rusqlite::Params,
) -> Result<Vec<Registration>> {
    let sql = format!("{REG_SELECT} {filter}");
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(params, map_registration)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

fn q_registration(conn: &Connection, id: i64) -> Result<Registration> {
    q_registrations(conn, "WHERE r.id = ?1", [id])?
        .pop()
        .ok_or(Error::RegistrationNotFound)
}

fn q_courses(conn: &Connection) -> Result<Vec<Course>> {
    let mut stmt = conn.prepare(&format!(
        "{COURSE_SELECT} ORDER BY CASE co.time_slot WHEN 'morning' THEN 0 ELSE 1 END, q.name"
    ))?;
    let rows = stmt.query_map([], |r| map_course(r, 0))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

fn q_call(conn: &Connection, id: i64) -> Result<Call> {
    conn.query_row(
        "SELECT id, number, status FROM calls WHERE id = ?1",
        [id],
        map_call,
    )
    .optional()?
    .ok_or(Error::CallNotFound)
}

fn q_open_call(conn: &Connection) -> Result<Option<Call>> {
    Ok(conn
        .query_row(
            "SELECT id, number, status FROM calls WHERE status = 'calling'",
            [],
            map_call,
        )
        .optional()?)
}

fn q_last_call_number(conn: &Connection) -> Result<i64> {
    Ok(
        conn.query_row("SELECT coalesce(max(number), 0) FROM calls", [], |r| {
            r.get(0)
        })?,
    )
}

fn q_semester_closures(conn: &Connection) -> Result<[Option<i64>; 2]> {
    let mut out = [None, None];
    let mut stmt = conn.prepare("SELECT number, closed_after_call FROM semesters")?;
    let rows = stmt.query_map([], |r| {
        Ok((r.get::<_, i64>(0)?, r.get::<_, Option<i64>>(1)?))
    })?;
    for row in rows {
        let (n, closed) = row?;
        if (1..=2).contains(&n) {
            out[(n - 1) as usize] = closed;
        }
    }
    Ok(out)
}

/// Vagas ocupadas por curso e semestre: inscrições convocadas ou matriculadas
/// mais convites de adiantamento pendentes (que reservam a vaga do 1º).
fn q_occupancy(conn: &Connection) -> Result<HashMap<i64, [i64; 2]>> {
    let mut out: HashMap<i64, [i64; 2]> = HashMap::new();
    let mut stmt = conn.prepare(
        "SELECT r.course_id, p.semester, count(*)
         FROM registration_placements p JOIN registrations r ON r.id = p.registration_id
         WHERE p.outcome IN ('pending', 'enrolled')
         GROUP BY r.course_id, p.semester
         UNION ALL
         SELECT r.course_id, 1, count(*)
         FROM call_entries ce JOIN registrations r ON r.id = ce.registration_id
         WHERE ce.kind = 'promotion' AND ce.outcome = 'pending'
         GROUP BY r.course_id",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, i64>(1)?,
            r.get::<_, i64>(2)?,
        ))
    })?;
    for row in rows {
        let (course, semester, count) = row?;
        if (1..=2).contains(&semester) {
            out.entry(course).or_default()[(semester - 1) as usize] += count;
        }
    }
    Ok(out)
}

/// Alunos que podem subir do 2º para o 1º semestre: estão matriculados no 2º
/// e não têm convite pendente nem recusado.
fn q_promotable(conn: &Connection) -> Result<Vec<Registration>> {
    let mut regs = q_registrations(
        conn,
        "WHERE p.semester = 2 AND p.outcome = 'enrolled' AND p.kind <> 'promotion'
           AND NOT EXISTS (
               SELECT 1 FROM call_entries o
               WHERE o.registration_id = r.id AND o.kind = 'promotion' AND o.outcome IN ('pending', 'declined')
           )",
        [],
    )?;
    // Aprovados primeiro: as classificações das duas listas não se comparam.
    sort_for_call(&mut regs);
    Ok(regs)
}

/// Cada curso não pode ter mais aprovados num semestre do que vagas nele.
/// O semestre sai da classificação, como na abertura da chamada 1; as vagas
/// são as da primeira linha do curso, como na criação do curso.
fn check_approved_fit(parsed: &ParsedSelection) -> Result<()> {
    let mut courses: Vec<(TimeSlot, &str, i64, [i64; 2])> = Vec::new();
    for reg in &parsed.registrations {
        let i = match courses
            .iter()
            .position(|c| c.0 == reg.time_slot && c.1 == reg.quota)
        {
            Some(i) => i,
            None => {
                courses.push((reg.time_slot, &reg.quota, reg.seats, [0, 0]));
                courses.len() - 1
            }
        };
        let per_semester = courses[i].2 / 2;
        let semester = if reg.ranking <= per_semester { 0 } else { 1 };
        courses[i].3[semester] += 1;
    }
    for (time_slot, quota, seats, counts) in courses {
        for (s, &count) in counts.iter().enumerate() {
            if count > seats / 2 {
                return Err(Error::TooManyApproved {
                    time_slot: time_slot.label(),
                    quota: quota.to_string(),
                    semester: s as i64 + 1,
                    count,
                    seats: seats / 2,
                });
            }
        }
    }
    Ok(())
}

fn sort_for_call(regs: &mut [Registration]) {
    regs.sort_by(list_order);
}

fn q_entry(
    conn: &Connection,
    call_id: i64,
    registration_id: i64,
    kind: EntryKind,
) -> Result<CallEntry> {
    conn.query_row(
        &format!(
            "{ENTRY_SELECT} WHERE ce.call_id = ?1 AND ce.registration_id = ?2 AND ce.kind = ?3"
        ),
        params![call_id, registration_id, kind.as_str()],
        map_entry,
    )
    .optional()?
    .ok_or(Error::EntryNotFound)
}

fn q_selection(conn: &Connection, kind: SelectionKind) -> Result<Option<Selection>> {
    Ok(conn
        .query_row(
            "SELECT id, kind, name, year, institution, degree FROM selections WHERE kind = ?1",
            [kind.as_str()],
            |r| {
                Ok(Selection {
                    id: r.get(0)?,
                    kind: enum_col(r, 1, SelectionKind::parse)?,
                    name: r.get(2)?,
                    year: r.get(3)?,
                    institution: r.get(4)?,
                    degree: r.get(5)?,
                })
            },
        )
        .optional()?)
}

/// Executa `change` e desfaz tudo se ele fizer algum semestre de `course_id`
/// passar do número de vagas (ou ficar ainda mais cheio do que já estava).
fn guard_seats(
    tx: &Transaction,
    course: &Course,
    change: impl FnOnce(&Transaction) -> Result<()>,
) -> Result<()> {
    let before = q_occupancy(tx)?
        .get(&course.id)
        .copied()
        .unwrap_or_default();
    change(tx)?;
    let after = q_occupancy(tx)?
        .get(&course.id)
        .copied()
        .unwrap_or_default();
    let limit = course.seats_per_semester();
    for s in 0..2 {
        if after[s] > before[s] && after[s] > limit {
            return Err(Error::SeatTaken);
        }
    }
    Ok(())
}

fn open_call_for(tx: &Connection, call_id: i64) -> Result<Call> {
    let call = q_call(tx, call_id)?;
    if call.status != CallStatus::Calling {
        return Err(Error::CallNotOpen);
    }
    Ok(call)
}

/// Registra a situação de uma convocação da chamada aberta.
///
/// - aprovados / lista de espera: convocado, matriculado ou faltoso;
/// - convite de adiantamento: convidado, aceitou ou recusou.
fn set_outcome_tx(
    tx: &Transaction,
    call_id: i64,
    registration_id: i64,
    kind: EntryKind,
    outcome: Outcome,
) -> Result<()> {
    open_call_for(tx, call_id)?;
    let entry = q_entry(tx, call_id, registration_id, kind)?;
    if !outcome.allowed(kind) {
        return Err(Error::InvalidOutcome);
    }
    if entry.outcome == outcome {
        return Ok(());
    }
    if kind != EntryKind::Promotion {
        let promotion: Option<String> = tx
            .query_row(
                "SELECT outcome FROM call_entries
                 WHERE call_id = ?1 AND registration_id = ?2 AND kind = 'promotion'",
                params![call_id, registration_id],
                |r| r.get(0),
            )
            .optional()?;
        if matches!(promotion.as_deref(), Some("pending" | "enrolled")) {
            return Err(Error::PromotionInProgress);
        }
    }
    let course = q_registration(tx, registration_id)?.course;
    guard_seats(tx, &course, |tx| {
        tx.execute(
            "UPDATE call_entries SET outcome = ?1 WHERE call_id = ?2 AND registration_id = ?3 AND kind = ?4",
            params![outcome.as_str(), call_id, registration_id, kind.as_str()],
        )?;
        Ok(())
    })
}

impl Sisu {
    /// Abre (ou cria) o banco no caminho dado.
    pub fn open(path: &Path) -> Result<Self> {
        Ok(Sisu {
            conn: db::open(path)?,
            path: Some(path.to_path_buf()),
        })
    }

    pub fn open_in_memory() -> Result<Self> {
        Ok(Sisu {
            conn: db::open_in_memory()?,
            path: None,
        })
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    pub fn connection(&self) -> &Connection {
        &self.conn
    }

    // ---------------------------------------------------------------- seleções

    pub fn selection(&self, kind: SelectionKind) -> Result<Option<Selection>> {
        q_selection(&self.conn, kind)
    }

    /// Importa o CSV de uma seleção. A lista de aprovados abre a chamada 1 com
    /// todos os aprovados, divididos entre os semestres pela classificação.
    pub fn load_selection(&mut self, kind: SelectionKind, year: i32, path: &Path) -> Result<()> {
        self.check_can_load(kind)?;
        let parsed = csv_import::parse_file(path, kind, year)?;
        self.load_parsed(parsed)
    }

    fn check_can_load(&self, kind: SelectionKind) -> Result<()> {
        let approved = self.selection(SelectionKind::Approved)?;
        let waitlist = self.selection(SelectionKind::Waitlist)?;
        match kind {
            SelectionKind::Approved if approved.is_some() || waitlist.is_some() => {
                Err(Error::ApprovedSelectionAlreadyExists)
            }
            SelectionKind::Waitlist if approved.is_none() => Err(Error::WaitlistRequiresApproved),
            SelectionKind::Waitlist if waitlist.is_some() => Err(Error::WaitlistAlreadyExists),
            _ => Ok(()),
        }
    }

    pub fn load_parsed(&mut self, parsed: ParsedSelection) -> Result<()> {
        self.check_can_load(parsed.kind)?;
        if parsed.kind == SelectionKind::Approved {
            check_approved_fit(&parsed)?;
        }
        let tx = self.conn.transaction()?;
        tx.execute(
            "INSERT INTO selections (kind, name, year, institution, degree) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![parsed.kind.as_str(), parsed.name, parsed.year, parsed.institution, parsed.degree],
        )?;
        let selection_id = tx.last_insert_rowid();
        let call_id = if parsed.kind == SelectionKind::Approved {
            tx.execute(
                "INSERT INTO calls (number, status) VALUES (1, 'calling')",
                [],
            )?;
            Some(tx.last_insert_rowid())
        } else {
            None
        };

        for reg in &parsed.registrations {
            let quota_id: i64 = tx.query_row(
                "INSERT INTO quotas (name) VALUES (?1)
                 ON CONFLICT (name) DO UPDATE SET name = excluded.name RETURNING id",
                [&reg.quota],
                |r| r.get(0),
            )?;
            // Um curso que já existe mantém as vagas e a nota de corte da
            // primeira importação.
            let (course_id, seats): (i64, i64) = tx.query_row(
                "INSERT INTO courses (time_slot, quota_id, seats, minimum_score) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT (time_slot, quota_id) DO UPDATE SET seats = courses.seats RETURNING id, seats",
                params![reg.time_slot.as_str(), quota_id, reg.seats, reg.minimum_score.0],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )?;
            let c = &reg.candidate;
            let existing: Option<i64> = tx
                .query_row("SELECT id FROM candidates WHERE cpf = ?1", [&c.cpf], |r| {
                    r.get(0)
                })
                .optional()?;
            let candidate_id = match existing {
                Some(id) => id,
                None => {
                    tx.execute(
                        "INSERT INTO candidates (cpf, name, social_name, birthdate, sex, mother_name, address_line,
                            address_line2, house_number, neighborhood, municipality, state, cep, email, phone1, phone2)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)",
                        params![
                            c.cpf, c.name, c.social_name, c.birthdate, c.sex, c.mother_name, c.address_line,
                            c.address_line2, c.house_number, c.neighborhood, c.municipality, c.state, c.cep,
                            c.email, c.phone1, c.phone2
                        ],
                    )?;
                    tx.last_insert_rowid()
                }
            };
            tx.execute(
                "INSERT INTO registrations (selection_id, candidate_id, course_id, enrollment_id, option,
                    languages_score, humanities_score, natural_sciences_score, mathematics_score, essay_score,
                    composite_score, ranking)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
                params![
                    selection_id,
                    candidate_id,
                    course_id,
                    reg.enrollment_id,
                    reg.option,
                    reg.languages_score.0,
                    reg.humanities_score.0,
                    reg.natural_sciences_score.0,
                    reg.mathematics_score.0,
                    reg.essay_score.0,
                    reg.composite_score.0,
                    reg.ranking
                ],
            )?;
            let registration_id = tx.last_insert_rowid();
            if let Some(call_id) = call_id {
                let semester = if reg.ranking <= seats / 2 { 1 } else { 2 };
                tx.execute(
                    "INSERT INTO call_entries (call_id, registration_id, kind, semester, outcome)
                     VALUES (?1, ?2, 'initial', ?3, 'pending')",
                    params![call_id, registration_id, semester],
                )?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// Exclui uma seleção. A lista de aprovados só pode ser excluída enquanto a
    /// chamada 1 está aberta e intocada; a de espera, enquanto ninguém dela foi
    /// convocado.
    pub fn delete_selection(&mut self, kind: SelectionKind) -> Result<()> {
        let selection = self.selection(kind)?.ok_or(Error::SelectionNotFound)?;
        let tx = self.conn.transaction()?;
        match kind {
            SelectionKind::Approved => {
                if q_selection(&tx, SelectionKind::Waitlist)?.is_some() {
                    return Err(Error::CannotDeleteApprovedWithWaitlist);
                }
                if q_last_call_number(&tx)? > 1 {
                    return Err(Error::CannotDeleteWithMultipleCalls);
                }
                if tx
                    .query_row(
                        "SELECT 1 FROM calls WHERE number = 1 AND status = 'done'",
                        [],
                        |_| Ok(()),
                    )
                    .optional()?
                    .is_some()
                {
                    return Err(Error::CannotDeleteWithClosedFirstCall);
                }
                let modified: i64 = tx.query_row(
                    "SELECT count(*) FROM call_entries WHERE outcome <> 'pending' OR kind = 'promotion'",
                    [],
                    |r| r.get(0),
                )?;
                if modified > 0 {
                    return Err(Error::SelectionHasModifiedEntries);
                }
                tx.execute_batch(
                    "DELETE FROM call_entries;
                     DELETE FROM calls;
                     DELETE FROM registrations;
                     DELETE FROM candidates;
                     DELETE FROM courses;
                     DELETE FROM quotas;
                     DELETE FROM selections;
                     UPDATE semesters SET closed_after_call = NULL;",
                )?;
            }
            SelectionKind::Waitlist => {
                let called: i64 = tx.query_row(
                    "SELECT count(*) FROM call_entries ce JOIN registrations r ON r.id = ce.registration_id
                     WHERE r.selection_id = ?1",
                    [selection.id],
                    |r| r.get(0),
                )?;
                if called > 0 {
                    return Err(Error::WaitlistAlreadyCalled);
                }
                tx.execute(
                    "DELETE FROM registrations WHERE selection_id = ?1",
                    [selection.id],
                )?;
                tx.execute("DELETE FROM selections WHERE id = ?1", [selection.id])?;
                tx.execute_batch(
                    "DELETE FROM candidates WHERE id NOT IN (SELECT candidate_id FROM registrations);
                     DELETE FROM courses WHERE id NOT IN (SELECT course_id FROM registrations);
                     DELETE FROM quotas WHERE id NOT IN (SELECT quota_id FROM courses);",
                )?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    // ------------------------------------------------------- inscrições/cursos

    pub fn courses(&self) -> Result<Vec<Course>> {
        q_courses(&self.conn)
    }

    /// Todas as inscrições, por curso e classificação.
    pub fn registrations(&self) -> Result<Vec<Registration>> {
        let mut regs = q_registrations(&self.conn, "", [])?;
        regs.sort_by(|a, b| {
            (
                a.course.time_slot,
                &a.course.quota,
                a.selection_kind == SelectionKind::Waitlist,
            )
                .cmp(&(
                    b.course.time_slot,
                    &b.course.quota,
                    b.selection_kind == SelectionKind::Waitlist,
                ))
                .then(call_order(
                    (a.ranking, a.composite_score, a.id),
                    (b.ranking, b.composite_score, b.id),
                ))
        });
        Ok(regs)
    }

    pub fn registration(&self, id: i64) -> Result<RegistrationDetail> {
        let registration = q_registration(&self.conn, id)?;
        let mut stmt = self.conn.prepare(&format!(
            "{ENTRY_SELECT} WHERE ce.registration_id = ?1
             ORDER BY c.number, CASE ce.kind WHEN 'promotion' THEN 1 ELSE 0 END"
        ))?;
        let history = stmt
            .query_map([id], map_entry)?
            .collect::<rusqlite::Result<_>>()?;
        Ok(RegistrationDetail {
            registration,
            history,
        })
    }

    // -------------------------------------------------------------- semestres

    pub fn semesters(&self) -> Result<Vec<SemesterInfo>> {
        let courses = q_courses(&self.conn)?;
        let occupancy = q_occupancy(&self.conn)?;
        let closures = q_semester_closures(&self.conn)?;
        let seats: i64 = courses.iter().map(Course::seats_per_semester).sum();
        Ok((1..=2)
            .map(|n| SemesterInfo {
                number: n,
                closed_after_call: closures[(n - 1) as usize],
                seats,
                occupied: occupancy.values().map(|o| o[(n - 1) as usize]).sum(),
            })
            .collect())
    }

    /// Vagas por curso e semestre.
    pub fn course_seats(&self) -> Result<Vec<CourseSeats>> {
        let occupancy = q_occupancy(&self.conn)?;
        let mut out = Vec::new();
        for course in q_courses(&self.conn)? {
            let occ = occupancy.get(&course.id).copied().unwrap_or_default();
            for semester in 1..=2 {
                out.push(CourseSeats {
                    seats: course.seats_per_semester(),
                    occupied: occ[(semester - 1) as usize],
                    semester,
                    course: course.clone(),
                });
            }
        }
        Ok(out)
    }

    /// Fecha um semestre: as próximas chamadas não convocam ninguém para ele.
    pub fn close_semester(&mut self, number: i64) -> Result<()> {
        check_semester(number)?;
        let tx = self.conn.transaction()?;
        if q_semester_closures(&tx)?[(number - 1) as usize].is_some() {
            return Err(Error::SemesterAlreadyClosed);
        }
        if q_open_call(&tx)?.is_some() {
            return Err(Error::CannotCloseSemesterWithOpenCall);
        }
        let last = q_last_call_number(&tx)?;
        if last == 0 {
            return Err(Error::NoCalls);
        }
        tx.execute(
            "UPDATE semesters SET closed_after_call = ?1 WHERE number = ?2",
            params![last, number],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Reabre um semestre, desde que nenhuma chamada tenha sido criada depois
    /// do fechamento.
    pub fn reopen_semester(&mut self, number: i64) -> Result<()> {
        check_semester(number)?;
        let tx = self.conn.transaction()?;
        let closed =
            q_semester_closures(&tx)?[(number - 1) as usize].ok_or(Error::SemesterNotClosed)?;
        if q_last_call_number(&tx)? > closed {
            return Err(Error::CannotReopenSemesterWithLaterCalls);
        }
        tx.execute(
            "UPDATE semesters SET closed_after_call = NULL WHERE number = ?1",
            [number],
        )?;
        tx.commit()?;
        Ok(())
    }

    // -------------------------------------------------------------- chamadas

    pub fn calls(&self) -> Result<Vec<CallSummary>> {
        let mut stmt = self
            .conn
            .prepare("SELECT id, number, status FROM calls ORDER BY number")?;
        let calls: Vec<Call> = stmt
            .query_map([], map_call)?
            .collect::<rusqlite::Result<_>>()?;
        let mut stmt = self.conn.prepare(
            "SELECT call_id, semester, kind, outcome, count(*) FROM call_entries GROUP BY call_id, semester, kind, outcome",
        )?;
        let mut counts: HashMap<i64, Vec<(i64, EntryKind, Outcome, i64)>> = HashMap::new();
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, i64>(1)?,
                enum_col(r, 2, EntryKind::parse)?,
                enum_col(r, 3, Outcome::parse)?,
                r.get::<_, i64>(4)?,
            ))
        })?;
        for row in rows {
            let (call, semester, kind, outcome, n) = row?;
            counts
                .entry(call)
                .or_default()
                .push((semester, kind, outcome, n));
        }
        Ok(calls
            .into_iter()
            .map(|call| {
                let mut semesters: Vec<CallSemesterSummary> = (1..=2)
                    .map(|s| CallSemesterSummary {
                        semester: s,
                        ..Default::default()
                    })
                    .collect();
                let mut pending = 0;
                for &(semester, kind, outcome, n) in
                    counts.get(&call.id).map(Vec::as_slice).unwrap_or(&[])
                {
                    let Some(s) = semesters.get_mut((semester - 1) as usize) else {
                        continue;
                    };
                    match kind {
                        EntryKind::Initial => s.initial += n,
                        EntryKind::Waitlist => s.waitlist += n,
                        EntryKind::Promotion => s.promotion += n,
                    }
                    match (kind, outcome) {
                        (EntryKind::Promotion, Outcome::Enrolled) => s.promotion_accepted += n,
                        (EntryKind::Promotion, _) => {}
                        (_, Outcome::Enrolled) => s.enrolled += n,
                        (_, Outcome::Absent) => s.absent += n,
                        _ => {}
                    }
                    if outcome == Outcome::Pending {
                        s.pending += n;
                        pending += n;
                    }
                }
                CallSummary {
                    call,
                    pending,
                    semesters,
                }
            })
            .collect())
    }

    pub fn call(&self, id: i64) -> Result<Call> {
        q_call(&self.conn, id)
    }

    pub fn open_call(&self) -> Result<Option<Call>> {
        q_open_call(&self.conn)
    }

    /// Convocações de uma chamada com a inscrição de cada uma.
    pub fn call_entries(&self, call_id: i64) -> Result<Vec<CallEntryDetail>> {
        q_call(&self.conn, call_id)?;
        let mut stmt = self
            .conn
            .prepare(&format!("{ENTRY_SELECT} WHERE ce.call_id = ?1"))?;
        let entries: Vec<CallEntry> = stmt
            .query_map([call_id], map_entry)?
            .collect::<rusqlite::Result<_>>()?;
        let regs: HashMap<i64, Registration> = q_registrations(
            &self.conn,
            "WHERE r.id IN (SELECT registration_id FROM call_entries WHERE call_id = ?1)",
            [call_id],
        )?
        .into_iter()
        .map(|r| (r.id, r))
        .collect();
        let mut out: Vec<CallEntryDetail> = entries
            .into_iter()
            .filter_map(|entry| {
                let registration = regs.get(&entry.registration_id)?.clone();
                Some(CallEntryDetail {
                    entry,
                    registration,
                })
            })
            .collect();
        out.sort_by(|a, b| {
            (
                a.entry.semester,
                a.registration.course.time_slot,
                &a.registration.course.quota,
            )
                .cmp(&(
                    b.entry.semester,
                    b.registration.course.time_slot,
                    &b.registration.course.quota,
                ))
                .then(list_order(&a.registration, &b.registration))
        });
        Ok(out)
    }

    /// Registra a situação de uma convocação da chamada aberta.
    ///
    /// - aprovados / lista de espera: convocado, matriculado ou faltoso;
    /// - convite de adiantamento: convidado, aceitou ou recusou.
    pub fn set_outcome(
        &mut self,
        call_id: i64,
        registration_id: i64,
        kind: EntryKind,
        outcome: Outcome,
    ) -> Result<()> {
        let tx = self.conn.transaction()?;
        set_outcome_tx(&tx, call_id, registration_id, kind, outcome)?;
        tx.commit()?;
        Ok(())
    }

    /// Aplica a mesma situação a várias convocações. Se alguma falhar, nada é
    /// gravado.
    pub fn set_outcomes(
        &mut self,
        call_id: i64,
        items: &[(i64, EntryKind)],
        outcome: Outcome,
    ) -> Result<()> {
        let tx = self.conn.transaction()?;
        for &(registration_id, kind) in items {
            set_outcome_tx(&tx, call_id, registration_id, kind, outcome)?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Vagas do 1º semestre por curso na chamada aberta e quem pode subir.
    /// Só lista cursos com vaga livre no 1º semestre, e nada se algum dos
    /// semestres estiver fechado.
    pub fn promotion_options(&self, call_id: i64) -> Result<Vec<PromotionOptions>> {
        let call = q_call(&self.conn, call_id)?;
        if call.status != CallStatus::Calling
            || q_semester_closures(&self.conn)?.iter().any(Option::is_some)
        {
            return Ok(vec![]);
        }
        let occupancy = q_occupancy(&self.conn)?;
        let promotable = q_promotable(&self.conn)?;
        Ok(q_courses(&self.conn)?
            .into_iter()
            .filter_map(|course| {
                let occupied = occupancy.get(&course.id).map(|o| o[0]).unwrap_or(0);
                let vacancies = (course.seats_per_semester() - occupied).max(0);
                if vacancies == 0 {
                    return None;
                }
                let eligible = promotable
                    .iter()
                    .filter(|r| r.course.id == course.id)
                    .cloned()
                    .collect();
                Some(PromotionOptions {
                    course,
                    vacancies,
                    eligible,
                })
            })
            .collect())
    }

    /// Convida um aluno matriculado no 2º semestre a subir para uma vaga livre
    /// do 1º semestre do mesmo curso, na chamada aberta. O convite reserva a
    /// vaga até o aluno aceitar ou recusar.
    pub fn offer_promotion(&mut self, call_id: i64, registration_id: i64) -> Result<()> {
        let tx = self.conn.transaction()?;
        open_call_for(&tx, call_id)?;
        let closures = q_semester_closures(&tx)?;
        if closures[0].is_some() {
            return Err(Error::FirstSemesterClosed);
        }
        // Quem sobe deixa a vaga do 2º para a próxima chamada; com o 2º
        // fechado ela ficaria vazia de vez (decisão do Gus, 18/12/2026).
        if closures[1].is_some() {
            return Err(Error::SecondSemesterClosed);
        }
        if !q_promotable(&tx)?.iter().any(|r| r.id == registration_id) {
            q_registration(&tx, registration_id)?;
            return Err(Error::PromotionNotAllowed);
        }
        let course = q_registration(&tx, registration_id)?.course;
        let occupied = q_occupancy(&tx)?.get(&course.id).map(|o| o[0]).unwrap_or(0);
        if occupied >= course.seats_per_semester() {
            return Err(Error::NoVacancyToPromote);
        }
        tx.execute(
            "INSERT INTO call_entries (call_id, registration_id, kind, semester, outcome)
             VALUES (?1, ?2, 'promotion', 1, 'pending')",
            params![call_id, registration_id],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Desfaz um convite de adiantamento da chamada aberta. O aluno volta a
    /// ocupar sua vaga no 2º semestre.
    pub fn withdraw_promotion(&mut self, call_id: i64, registration_id: i64) -> Result<()> {
        let tx = self.conn.transaction()?;
        open_call_for(&tx, call_id)?;
        q_entry(&tx, call_id, registration_id, EntryKind::Promotion)?;
        let course = q_registration(&tx, registration_id)?.course;
        guard_seats(&tx, &course, |tx| {
            tx.execute(
                "DELETE FROM call_entries WHERE call_id = ?1 AND registration_id = ?2 AND kind = 'promotion'",
                params![call_id, registration_id],
            )?;
            Ok(())
        })?;
        tx.commit()?;
        Ok(())
    }

    fn plan(conn: &Connection) -> Result<CallPlan> {
        if q_open_call(conn)?.is_some() {
            return Err(Error::OpenCallExists);
        }
        let last = q_last_call_number(conn)?;
        if last == 0 {
            return Err(Error::NoCalls);
        }
        let closures = q_semester_closures(conn)?;
        let open = [closures[0].is_none(), closures[1].is_none()];
        if !open[0] && !open[1] {
            return Err(Error::AllSemestersClosed);
        }
        let courses = q_courses(conn)?;
        let occupancy = q_occupancy(conn)?;
        let waitlist = q_registrations(
            conn,
            "WHERE s.kind = 'waitlist' AND NOT EXISTS (SELECT 1 FROM call_entries ce WHERE ce.registration_id = r.id)",
            [],
        )?;
        // Só há convites com os dois semestres abertos: com o 1º fechado não
        // há para onde subir; com o 2º fechado a vaga que o aluno deixa lá
        // nunca seria preenchida (decisão do Gus, 18/12/2026).
        let promotable = if open[0] && open[1] {
            q_promotable(conn)?
        } else {
            vec![]
        };
        let input: Vec<allocation::Course> = courses
            .iter()
            .map(|c| allocation::Course {
                id: c.id,
                seats_per_semester: c.seats_per_semester(),
                occupied: occupancy.get(&c.id).copied().unwrap_or_default(),
                waitlist: waitlist
                    .iter()
                    .filter(|r| r.course.id == c.id)
                    .map(|r| allocation::Candidate {
                        registration_id: r.id,
                        ranking: r.ranking,
                        composite_score: r.composite_score,
                    })
                    .collect(),
                promotable: promotable
                    .iter()
                    .filter(|r| r.course.id == c.id)
                    .map(|r| r.id)
                    .collect(),
            })
            .collect();
        let by_id: HashMap<i64, &Registration> = waitlist
            .iter()
            .chain(&promotable)
            .map(|r| (r.id, r))
            .collect();
        let pick = |ids: &[i64]| ids.iter().map(|id| by_id[id].clone()).collect::<Vec<_>>();
        let results = allocation::plan(open, &input);
        let courses = courses
            .into_iter()
            .zip(results)
            .map(|(course, r)| CoursePlan {
                course,
                vacancies: r.vacancies,
                promotions: pick(&r.promotions),
                waitlist1: pick(&r.waitlist[0]),
                waitlist2: pick(&r.waitlist[1]),
            })
            .collect();
        let semesters = {
            let seats: i64 = input.iter().map(|c| c.seats_per_semester).sum();
            (1..=2)
                .map(|n| SemesterInfo {
                    number: n,
                    closed_after_call: closures[(n - 1) as usize],
                    seats,
                    occupied: occupancy.values().map(|o| o[(n - 1) as usize]).sum(),
                })
                .collect()
        };
        Ok(CallPlan {
            number: last + 1,
            semesters,
            courses,
        })
    }

    /// O que a próxima chamada faria, sem criá-la.
    pub fn preview_call(&self) -> Result<CallPlan> {
        Self::plan(&self.conn)
    }

    /// Cria a próxima chamada exatamente como a prévia mostra.
    pub fn create_call(&mut self) -> Result<Call> {
        let tx = self.conn.transaction()?;
        let plan = Self::plan(&tx)?;
        if plan.vacancies() == 0 {
            return Err(Error::AllCoursesFull);
        }
        if plan.total() == 0 {
            return Err(Error::NoCandidatesToCall);
        }
        tx.execute(
            "INSERT INTO calls (number, status) VALUES (?1, 'calling')",
            [plan.number],
        )?;
        let call_id = tx.last_insert_rowid();
        for course in &plan.courses {
            // Convites para subir antes da lista de espera.
            for reg in &course.promotions {
                tx.execute(
                    "INSERT INTO call_entries (call_id, registration_id, kind, semester, outcome)
                     VALUES (?1, ?2, 'promotion', 1, 'pending')",
                    params![call_id, reg.id],
                )?;
            }
            for semester in 1..=2 {
                for reg in course.called(semester) {
                    tx.execute(
                        "INSERT INTO call_entries (call_id, registration_id, kind, semester, outcome)
                         VALUES (?1, ?2, 'waitlist', ?3, 'pending')",
                        params![call_id, reg.id, semester],
                    )?;
                }
            }
        }
        let call = q_call(&tx, call_id)?;
        tx.commit()?;
        Ok(call)
    }

    pub fn close_call(&mut self, call_id: i64) -> Result<()> {
        let tx = self.conn.transaction()?;
        open_call_for(&tx, call_id)?;
        let pending: i64 = tx.query_row(
            "SELECT count(*) FROM call_entries WHERE call_id = ?1 AND outcome = 'pending'",
            [call_id],
            |r| r.get(0),
        )?;
        if pending > 0 {
            return Err(Error::CallHasPendingEntries);
        }
        tx.execute("UPDATE calls SET status = 'done' WHERE id = ?1", [call_id])?;
        tx.commit()?;
        Ok(())
    }

    /// Reabre a última chamada fechada.
    pub fn reopen_call(&mut self, call_id: i64) -> Result<()> {
        let tx = self.conn.transaction()?;
        let call = q_call(&tx, call_id)?;
        if call.status == CallStatus::Calling {
            return Ok(());
        }
        if q_last_call_number(&tx)? > call.number {
            return Err(Error::CannotReopenCallWithLaterCalls);
        }
        if q_semester_closures(&tx)?
            .iter()
            .flatten()
            .any(|&c| c >= call.number)
        {
            return Err(Error::SemesterClosedAfterCall);
        }
        tx.execute(
            "UPDATE calls SET status = 'calling' WHERE id = ?1",
            [call_id],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Exclui a última chamada (aberta), desfazendo tudo o que ela fez.
    pub fn delete_call(&mut self, call_id: i64) -> Result<()> {
        let tx = self.conn.transaction()?;
        let call = q_call(&tx, call_id)?;
        if call.number == 1 {
            return Err(Error::CannotDeleteFirstCall);
        }
        if q_last_call_number(&tx)? > call.number {
            return Err(Error::CannotDeleteCallWithLaterCalls);
        }
        if call.status == CallStatus::Done {
            return Err(Error::CannotDeleteClosedCall);
        }
        if q_semester_closures(&tx)?
            .iter()
            .flatten()
            .any(|&c| c >= call.number)
        {
            return Err(Error::SemesterClosedAfterCall);
        }
        tx.execute("DELETE FROM calls WHERE id = ?1", [call_id])?;
        tx.commit()?;
        Ok(())
    }

    // ----------------------------------------------------- arquivos e dados

    /// Copia o banco inteiro para `path`.
    ///
    /// Grava num arquivo temporário ao lado do destino e só então o renomeia,
    /// para que uma falha no meio não apague um backup que já existia.
    pub fn backup(&self, path: &Path) -> Result<()> {
        self.refuse_own_file(path)?;
        let name = path
            .file_name()
            .ok_or_else(|| Error::FileNotFound(path.to_path_buf()))?;
        let mut tmp_name = name.to_os_string();
        tmp_name.push(".sisu-tmp");
        let tmp = path.with_file_name(tmp_name);
        if tmp.exists() {
            std::fs::remove_file(&tmp)?;
        }
        let written = self
            .conn
            .backup(MAIN_DB, &tmp, None::<fn(rusqlite::backup::Progress)>)
            .map_err(Error::from)
            .and_then(|()| std::fs::rename(&tmp, path).map_err(Error::from));
        if written.is_err() {
            let _ = std::fs::remove_file(&tmp);
        }
        written
    }

    /// Recusa usar o próprio arquivo do banco (ou seus arquivos auxiliares)
    /// como backup ou origem de restauração.
    fn refuse_own_file(&self, path: &Path) -> Result<()> {
        let Some(db) = &self.path else {
            return Ok(());
        };
        let canon = |p: &Path| -> Option<PathBuf> {
            let dir = p.parent().filter(|d| !d.as_os_str().is_empty());
            let dir = dir.unwrap_or(Path::new("."));
            Some(dir.canonicalize().ok()?.join(p.file_name()?))
        };
        let (Some(db), Some(target)) = (canon(db), canon(path)) else {
            return Ok(());
        };
        let same = ["", "-wal", "-shm", "-journal"].iter().any(|suffix| {
            let mut own = db.as_os_str().to_os_string();
            own.push(suffix);
            // Windows e macOS costumam usar sistemas de arquivos que não
            // diferenciam maiúsculas (SISU2.db é o mesmo arquivo que sisu2.db).
            if cfg!(any(windows, target_os = "macos")) {
                own.to_string_lossy().to_lowercase()
                    == target.as_os_str().to_string_lossy().to_lowercase()
            } else {
                own == target.as_os_str()
            }
        });
        if same {
            return Err(Error::BackupIsDatabase);
        }
        Ok(())
    }

    /// Substitui todos os dados pelos de um backup desta versão.
    pub fn restore(&mut self, path: &Path) -> Result<()> {
        if !path.exists() {
            return Err(Error::FileNotFound(path.to_path_buf()));
        }
        self.refuse_own_file(path)?;
        {
            let src = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
                .map_err(|_| Error::InvalidBackup)?;
            let version: i64 = src
                .pragma_query_value(None, "user_version", |r| r.get(0))
                .map_err(|_| Error::InvalidBackup)?;
            if version == 0 {
                db::check_version(&src, Some(path))?;
                return Err(Error::InvalidBackup);
            }
            if version > db::SCHEMA_VERSION {
                return Err(Error::NewerDatabase(version));
            }
            if version < db::SCHEMA_VERSION {
                return Err(Error::OlderBackup(version));
            }
        }
        self.conn
            .restore(MAIN_DB, path, None::<fn(rusqlite::backup::Progress)>)?;
        self.conn.pragma_update(None, "foreign_keys", true)?;
        Ok(())
    }

    /// Fecha e apaga o arquivo do banco.
    pub fn destroy(self) -> Result<()> {
        let path = self.path.clone();
        drop(self.conn);
        if let Some(path) = path {
            for suffix in ["", "-wal", "-shm", "-journal"] {
                let p = PathBuf::from(format!("{}{suffix}", path.display()));
                if p.exists() {
                    std::fs::remove_file(p)?;
                }
            }
        }
        Ok(())
    }

    /// Inscrições matriculadas que ocupam vaga num semestre e turno (lista de
    /// presença).
    pub fn enrolled(&self, time_slot: TimeSlot, semester: i64) -> Result<Vec<Registration>> {
        check_semester(semester)?;
        let mut regs = q_registrations(
            &self.conn,
            "WHERE p.outcome = 'enrolled' AND p.semester = ?1 AND co.time_slot = ?2",
            params![semester, time_slot.as_str()],
        )?;
        sort_for_call(&mut regs);
        Ok(regs)
    }

    pub fn all_enrolled(&self) -> Result<Vec<Registration>> {
        let mut regs = q_registrations(&self.conn, "WHERE p.outcome = 'enrolled'", [])?;
        regs.sort_by(|a, b| {
            (a.semester(), a.course.time_slot, &a.course.quota)
                .cmp(&(b.semester(), b.course.time_slot, &b.course.quota))
                .then(list_order(a, b))
        });
        Ok(regs)
    }
}
