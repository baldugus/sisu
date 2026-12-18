//! Relatórios em PDF (listas de convocados e lista de presença) e exportação
//! CSV, com os mesmos layouts do app anterior.

use std::path::Path;

use crate::error::{Error, Result};
use crate::export;
use crate::model::*;
use crate::pdf::{Block, Document, Row, Text, render};
use crate::service::Sisu;

/// Listas de uma chamada.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CallList {
    /// Para publicar no site: ordem, nome, nota, inscrição.
    Website,
    /// Para a matrícula presencial: com coluna de assinatura.
    Enrollment,
    /// Com e-mail, para contato.
    Email,
}

impl CallList {
    pub const ALL: [CallList; 3] = [CallList::Website, CallList::Enrollment, CallList::Email];

    pub fn label(self) -> &'static str {
        match self {
            CallList::Website => "Lista para o site",
            CallList::Enrollment => "Lista de matrícula (assinaturas)",
            CallList::Email => "Lista com e-mails",
        }
    }

    pub fn file_stem(self) -> &'static str {
        match self {
            CallList::Website => "site",
            CallList::Enrollment => "matricula",
            CallList::Email => "emails",
        }
    }
}

fn header_style(s: impl Into<String>) -> Text {
    Text::new(s).size(11.0).bold().center()
}

fn title_row(quota: &str) -> Row {
    Row::text(20.0, Text::new(quota).bold().center().top(10.0))
}

/// Um bloco de uma lista da chamada: as convocações de uma cota, ou os alunos
/// do 2º semestre dessa cota convidados a antecipar para o 1º.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallListGroup {
    pub course: Course,
    /// Convites para subir do 2º semestre (bloco próprio, depois das
    /// convocações, para não se misturar à ordem da lista de espera).
    pub invited: bool,
    pub registrations: Vec<Registration>,
}

impl CallListGroup {
    pub fn title(&self) -> String {
        if self.invited {
            format!(
                "{}: alunos do 2º semestre convidados a antecipar",
                self.course.quota
            )
        } else {
            self.course.quota.clone()
        }
    }
}

/// Inscrições de uma chamada, num turno e semestre, agrupadas por cota. Em
/// cada cota vêm primeiro as convocações (aprovados ou lista de espera) e
/// depois, num bloco separado, os convites para subir do 2º semestre. Os
/// convites recusados não entram.
pub fn call_list_groups(
    sisu: &Sisu,
    call_id: i64,
    slot: TimeSlot,
    semester: i64,
) -> Result<Vec<CallListGroup>> {
    let entries = sisu.call_entries(call_id)?;
    let mut groups = Vec::new();
    for course in sisu.courses()?.into_iter().filter(|c| c.time_slot == slot) {
        for invited in [false, true] {
            let mut regs: Vec<Registration> = entries
                .iter()
                .filter(|e| {
                    e.entry.semester == semester
                        && e.registration.course.id == course.id
                        && (e.entry.kind == EntryKind::Promotion) == invited
                        && e.entry.outcome != Outcome::Declined
                })
                .map(|e| e.registration.clone())
                .collect();
            if regs.is_empty() {
                continue;
            }
            regs.sort_by(list_order);
            groups.push(CallListGroup {
                course: course.clone(),
                invited,
                registrations: regs,
            });
        }
    }
    Ok(groups)
}

pub fn call_list_document(
    sisu: &Sisu,
    list: CallList,
    call_id: i64,
    slot: TimeSlot,
    semester: i64,
) -> Result<Document> {
    if semester != 1 && semester != 2 {
        return Err(Error::InvalidSemester);
    }
    let call = sisu.call(call_id)?;
    // A chamada 1 é a chamada regular (lista de aprovados); a chamada N é a
    // lista de espera N-1.
    let (kind_label, selection_kind) = if call.number == 1 {
        ("CHAMADA REGULAR".to_string(), SelectionKind::Approved)
    } else {
        (
            format!("LISTA DE ESPERA {}", call.number - 1),
            SelectionKind::Waitlist,
        )
    };
    let approved = sisu
        .selection(SelectionKind::Approved)?
        .ok_or(Error::SelectionNotFound)?;
    let selection = sisu.selection(selection_kind)?.unwrap_or(approved);

    let header = vec![
        Row::text(7.0, header_style(selection.institution.clone())),
        Row::text(
            7.0,
            header_style(format!(
                "{kind_label} - {} - {semester}o. Semestre",
                selection.year
            )),
        ),
        Row::text(7.0, header_style(selection.degree.clone())),
        Row::text(7.0, header_style(format!("TURNO: {}", slot.upper_label()))),
    ];

    let head = |s: &str| Text::new(s).bold();
    let (landscape, list_header) = match list {
        CallList::Website => (
            false,
            Row::cols(
                10.0,
                vec![
                    (1, head("ORDEM")),
                    (7, head("NOME DO CANDIDATO")),
                    (1, head("NOTA")),
                    (3, head("INSCRIÇÃO DO ENEM")),
                ],
            ),
        ),
        CallList::Enrollment => (
            true,
            Row::cols(
                10.0,
                vec![
                    (1, head("ORDEM")),
                    (5, head("NOME DO CANDIDATO")),
                    (1, head("NOTA")),
                    (2, head("INSCRIÇÃO DO ENEM")),
                    (5, head("ASSINATURA")),
                ],
            ),
        ),
        CallList::Email => (
            true,
            Row::cols(
                10.0,
                vec![
                    (1, head("ORDEM")),
                    (5, head("NOME DO CANDIDATO")),
                    (1, head("NOTA")),
                    (2, head("INSCRIÇÃO DO ENEM")),
                    (5, head("EMAIL")),
                ],
            ),
        ),
    };

    let blocks = call_list_groups(sisu, call_id, slot, semester)?
        .into_iter()
        .map(|group| {
            let mut rows = vec![title_row(&group.title()), list_header.clone()];
            for (i, r) in group.registrations.iter().enumerate() {
                let order = Text::new((i + 1).to_string());
                let name = Text::new(r.candidate.name.clone());
                let score = Text::new(r.composite_score.to_string());
                let id = Text::new(r.enrollment_id.clone());
                rows.push(Row::cols(
                    5.0,
                    match list {
                        CallList::Website => vec![(1, order), (7, name), (1, score), (3, id)],
                        CallList::Enrollment => {
                            vec![
                                (1, order),
                                (5, name),
                                (1, score),
                                (2, id),
                                (5, Text::new("_".repeat(30))),
                            ]
                        }
                        CallList::Email => {
                            vec![
                                (1, order),
                                (5, name),
                                (1, score),
                                (2, id),
                                (5, Text::new(r.candidate.email.clone())),
                            ]
                        }
                    },
                ));
            }
            Block { rows, keep: 3 }
        })
        .collect();

    Ok(Document {
        landscape,
        header,
        blocks,
    })
}

/// Lista de presença dos matriculados de um semestre e turno.
pub fn attendance_document(sisu: &Sisu, slot: TimeSlot, semester: i64) -> Result<Document> {
    let selection = sisu
        .selection(SelectionKind::Approved)?
        .ok_or(Error::SelectionNotFound)?;
    let enrolled = sisu.enrolled(slot, semester)?;
    let left = |s: String| Text::new(s).size(11.0).bold();
    let header = vec![
        Row::text(
            7.0,
            header_style(format!(
                "LISTA DE PRESENÇA - {} {}.{semester}",
                selection.institution, selection.year
            )),
        ),
        Row::text(7.0, header_style(format!("TURNO: {}", slot.upper_label()))),
        Row::text(7.0, left("DISCIPLINA:".into())),
        Row::text(7.0, left("PROFESSOR:".into())),
        Row::text(7.0, left(format!("DATA: ____/____/{}", selection.year))),
    ];
    let list_header = Row::cols(
        10.0,
        vec![
            (1, Text::new("Seq.").bold()),
            (5, Text::new("Nome").bold()),
            (6, Text::new("Assinatura").bold()),
        ],
    );
    let mut blocks = Vec::new();
    for course in sisu.courses()?.into_iter().filter(|c| c.time_slot == slot) {
        let regs: Vec<&Registration> = enrolled
            .iter()
            .filter(|r| r.course.id == course.id)
            .collect();
        if regs.is_empty() {
            continue;
        }
        let mut rows = vec![title_row(&course.quota), list_header.clone()];
        for (i, r) in regs.iter().enumerate() {
            rows.push(Row::cols(
                5.0,
                vec![
                    (1, Text::new((i + 1).to_string())),
                    (5, Text::new(r.candidate.name.clone())),
                    (6, Text::new("_".repeat(50))),
                ],
            ));
        }
        blocks.push(Block { rows, keep: 3 });
    }
    Ok(Document {
        landscape: true,
        header,
        blocks,
    })
}

pub fn write_call_list(
    sisu: &Sisu,
    list: CallList,
    call_id: i64,
    slot: TimeSlot,
    semester: i64,
    path: &Path,
) -> Result<()> {
    let doc = call_list_document(sisu, list, call_id, slot, semester)?;
    std::fs::write(path, render(&doc))?;
    Ok(())
}

pub fn write_attendance(sisu: &Sisu, slot: TimeSlot, semester: i64, path: &Path) -> Result<()> {
    let doc = attendance_document(sisu, slot, semester)?;
    std::fs::write(path, render(&doc))?;
    Ok(())
}

pub fn write_enrolled_csv(sisu: &Sisu, path: &Path) -> Result<()> {
    export::export_enrolled(path, &sisu.all_enrolled()?)
}
