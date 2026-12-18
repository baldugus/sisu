//! Testes de integração do ciclo de admissão com banco em memória.

use std::path::PathBuf;

use sisu_core::reports::{self, CallList};
use sisu_core::*;

fn data(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/data")
        .join(name)
}

fn sisu_with(approved: &str, waitlist: Option<&str>) -> Sisu {
    let mut s = Sisu::open_in_memory().unwrap();
    s.load_selection(SelectionKind::Approved, 2026, &data(approved))
        .unwrap();
    if let Some(w) = waitlist {
        s.load_selection(SelectionKind::Waitlist, 2026, &data(w))
            .unwrap();
    }
    s
}

fn reg_id(s: &Sisu, name: &str) -> i64 {
    s.registrations()
        .unwrap()
        .into_iter()
        .find(|r| r.candidate.name == name)
        .unwrap()
        .id
}

fn reg(s: &Sisu, name: &str) -> Registration {
    s.registrations()
        .unwrap()
        .into_iter()
        .find(|r| r.candidate.name == name)
        .unwrap()
}

fn set(s: &mut Sisu, call: i64, name: &str, kind: EntryKind, outcome: Outcome) -> Result<()> {
    let id = reg_id(s, name);
    s.set_outcome(call, id, kind, outcome)
}

fn first_call(s: &Sisu) -> i64 {
    s.calls().unwrap()[0].call.id
}

#[test]
fn approved_import_opens_first_call_split_by_ranking() {
    let s = sisu_with("approved_split.csv", None);
    let calls = s.calls().unwrap();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].call.number, 1);
    assert_eq!(calls[0].call.status, CallStatus::Calling);
    assert_eq!(calls[0].pending, 5);
    // Matutino tem 4 vagas (2 por semestre): classificação 1-2 → 1º, 3 → 2º.
    assert_eq!(reg(&s, "João Silva").semester(), Some(1));
    assert_eq!(reg(&s, "Maria Santos").semester(), Some(1));
    assert_eq!(reg(&s, "Carlos Ferreira").semester(), Some(2));
    assert_eq!(reg(&s, "João Silva").status(), RegistrationStatus::Called);
    let selection = s.selection(SelectionKind::Approved).unwrap().unwrap();
    assert_eq!(selection.year, 2026);
    assert!(selection.institution.starts_with("FAETERJ"));
}

#[test]
fn import_order_rules() {
    let mut s = Sisu::open_in_memory().unwrap();
    assert!(matches!(
        s.load_selection(SelectionKind::Waitlist, 2026, &data("waitlist_small.csv")),
        Err(Error::WaitlistRequiresApproved)
    ));
    s.load_selection(SelectionKind::Approved, 2026, &data("approved_small.csv"))
        .unwrap();
    assert!(matches!(
        s.load_selection(SelectionKind::Approved, 2026, &data("approved_small.csv")),
        Err(Error::ApprovedSelectionAlreadyExists)
    ));
    s.load_selection(SelectionKind::Waitlist, 2026, &data("waitlist_small.csv"))
        .unwrap();
    assert!(matches!(
        s.load_selection(SelectionKind::Waitlist, 2026, &data("waitlist_small.csv")),
        Err(Error::WaitlistAlreadyExists)
    ));
    // Lista de espera não é convocada na importação.
    assert_eq!(
        reg(&s, "Lucas Almeida").status(),
        RegistrationStatus::Waitlisted
    );
}

#[test]
fn import_errors_leave_database_untouched() {
    let mut s = Sisu::open_in_memory().unwrap();
    assert!(matches!(
        s.load_selection(
            SelectionKind::Approved,
            2026,
            &data("approved_odd_seats.csv")
        ),
        Err(Error::OddSeatsCount { .. })
    ));
    assert!(matches!(
        s.load_selection(
            SelectionKind::Approved,
            2026,
            &data("invalid_missing_fields.csv")
        ),
        Err(Error::LineMapping { line: 1, .. })
    ));
    assert!(matches!(
        s.load_selection(SelectionKind::Approved, 2026, &data("nao_existe.csv")),
        Err(Error::FileNotFound(_))
    ));
    // Mais aprovados que vagas num semestre: 4 vagas (2 por semestre) e 8
    // aprovados, 6 deles classificados para o 2º.
    let dir = tempfile::tempdir().unwrap();
    let approved = std::fs::read_to_string(data("approved_promotion.csv")).unwrap();
    let waitlist = std::fs::read_to_string(data("waitlist_promotion.csv")).unwrap();
    let extra: String = waitlist.lines().skip(1).map(|l| format!("{l}\n")).collect();
    let crowded = dir.path().join("crowded.csv");
    std::fs::write(&crowded, format!("{}\n{extra}", approved.trim_end())).unwrap();
    let err = s
        .load_selection(SelectionKind::Approved, 2026, &crowded)
        .unwrap_err();
    assert!(matches!(
        err,
        Error::TooManyApproved {
            semester: 2,
            count: 6,
            seats: 2,
            ..
        }
    ));
    assert!(err.to_string().contains("Matutino"), "{err}");
    assert!(s.selection(SelectionKind::Approved).unwrap().is_none());
    assert!(s.calls().unwrap().is_empty());
}

#[test]
fn close_call_requires_every_outcome() {
    let mut s = sisu_with("approved_promotion.csv", None);
    let call = first_call(&s);
    assert!(matches!(
        s.close_call(call),
        Err(Error::CallHasPendingEntries)
    ));
    for name in ["Aluno 01", "Aluno 02", "Aluno 03"] {
        set(&mut s, call, name, EntryKind::Initial, Outcome::Enrolled).unwrap();
    }
    set(
        &mut s,
        call,
        "Aluno 04",
        EntryKind::Initial,
        Outcome::Absent,
    )
    .unwrap();
    assert!(matches!(
        set(
            &mut s,
            call,
            "Aluno 04",
            EntryKind::Initial,
            Outcome::Declined
        ),
        Err(Error::InvalidOutcome)
    ));
    s.close_call(call).unwrap();
    assert!(matches!(
        set(
            &mut s,
            call,
            "Aluno 04",
            EntryKind::Initial,
            Outcome::Enrolled
        ),
        Err(Error::CallNotOpen)
    ));
    assert_eq!(reg(&s, "Aluno 04").status(), RegistrationStatus::Absent);
    assert_eq!(reg(&s, "Aluno 04").semester(), None);
    // Reabrir a última chamada é permitido.
    s.reopen_call(call).unwrap();
    set(
        &mut s,
        call,
        "Aluno 04",
        EntryKind::Initial,
        Outcome::Enrolled,
    )
    .unwrap();
}

#[test]
fn bulk_outcomes_are_all_or_nothing() {
    let mut s = sisu_with("approved_promotion.csv", None);
    let call = first_call(&s);
    let ids: Vec<(i64, EntryKind)> = s
        .registrations()
        .unwrap()
        .iter()
        .map(|r| (r.id, EntryKind::Initial))
        .collect();
    let mut with_bad = ids.clone();
    with_bad.push((9999, EntryKind::Initial));
    assert!(s.set_outcomes(call, &with_bad, Outcome::Enrolled).is_err());
    assert!(
        s.registrations()
            .unwrap()
            .iter()
            .all(|r| r.status() == RegistrationStatus::Called)
    );
    s.set_outcomes(call, &ids, Outcome::Enrolled).unwrap();
    assert!(
        s.registrations()
            .unwrap()
            .iter()
            .all(|r| r.status() == RegistrationStatus::Enrolled)
    );
}

/// O fluxo dos prints: alguém do 1º semestre falta, um aluno do 2º sobe para
/// a vaga dele, e a lista de espera completa o 2º semestre.
#[test]
fn promotion_fills_first_semester_and_waitlist_fills_second() {
    let mut s = sisu_with("approved_promotion.csv", Some("waitlist_promotion.csv"));
    let call = first_call(&s);
    set(
        &mut s,
        call,
        "Aluno 01",
        EntryKind::Initial,
        Outcome::Enrolled,
    )
    .unwrap();
    set(
        &mut s,
        call,
        "Aluno 02",
        EntryKind::Initial,
        Outcome::Absent,
    )
    .unwrap();
    set(
        &mut s,
        call,
        "Aluno 03",
        EntryKind::Initial,
        Outcome::Enrolled,
    )
    .unwrap();
    set(
        &mut s,
        call,
        "Aluno 04",
        EntryKind::Initial,
        Outcome::Enrolled,
    )
    .unwrap();

    let options = s.promotion_options(call).unwrap();
    assert_eq!(options.len(), 1);
    assert_eq!(options[0].vacancies, 1);
    let eligible: Vec<&str> = options[0]
        .eligible
        .iter()
        .map(|r| r.candidate.name.as_str())
        .collect();
    assert_eq!(eligible, ["Aluno 03", "Aluno 04"]);

    let a3 = reg_id(&s, "Aluno 03");
    s.offer_promotion(call, a3).unwrap();
    // O convite reserva a vaga: não há outra para oferecer.
    assert!(s.promotion_options(call).unwrap().is_empty());
    assert!(matches!(
        s.offer_promotion(call, reg_id(&s, "Aluno 04")),
        Err(Error::NoVacancyToPromote)
    ));
    // Enquanto há convite, o aluno continua no 2º semestre e não dá para mexer lá.
    assert_eq!(reg(&s, "Aluno 03").semester(), Some(2));
    assert!(matches!(
        s.set_outcome(call, a3, EntryKind::Initial, Outcome::Absent),
        Err(Error::PromotionInProgress)
    ));
    // Convite pendente impede fechar a chamada.
    assert!(matches!(
        s.close_call(call),
        Err(Error::CallHasPendingEntries)
    ));

    s.set_outcome(call, a3, EntryKind::Promotion, Outcome::Enrolled)
        .unwrap();
    assert_eq!(reg(&s, "Aluno 03").semester(), Some(1));
    assert_eq!(reg(&s, "Aluno 03").status(), RegistrationStatus::Enrolled);
    // A falta não pode ser desfeita: a vaga foi ocupada pelo adiantamento.
    assert!(matches!(
        set(
            &mut s,
            call,
            "Aluno 02",
            EntryKind::Initial,
            Outcome::Pending
        ),
        Err(Error::SeatTaken)
    ));

    let sem = s.semesters().unwrap();
    assert_eq!((sem[0].occupied, sem[1].occupied), (2, 1));
    s.close_call(call).unwrap();

    // Próxima chamada: 1º cheio, a vaga liberada no 2º vai para a espera.
    let plan = s.preview_call().unwrap();
    assert_eq!(plan.number, 2);
    assert_eq!(plan.waitlist(1), 0);
    let names: Vec<&str> = plan.courses[0]
        .waitlist2
        .iter()
        .map(|r| r.candidate.name.as_str())
        .collect();
    assert_eq!(names, ["Aluno 05"]);
    let call2 = s.create_call().unwrap();
    assert_eq!(call2.number, 2);
    assert_eq!(reg(&s, "Aluno 05").semester(), Some(2));
    assert_eq!(reg(&s, "Aluno 06").status(), RegistrationStatus::Waitlisted);

    // Histórico do aluno que subiu.
    let detail = s.registration(a3).unwrap();
    let kinds: Vec<EntryKind> = detail.history.iter().map(|e| e.kind).collect();
    assert_eq!(kinds, [EntryKind::Initial, EntryKind::Promotion]);
}

/// Se ninguém do 2º aceita subir, a lista de espera preenche o 1º (o caso
/// "improvável mas não impossível").
#[test]
fn declined_promotions_let_waitlist_fill_first_semester() {
    let mut s = sisu_with("approved_promotion.csv", Some("waitlist_promotion.csv"));
    let call = first_call(&s);
    set(
        &mut s,
        call,
        "Aluno 01",
        EntryKind::Initial,
        Outcome::Enrolled,
    )
    .unwrap();
    set(
        &mut s,
        call,
        "Aluno 02",
        EntryKind::Initial,
        Outcome::Absent,
    )
    .unwrap();
    set(
        &mut s,
        call,
        "Aluno 03",
        EntryKind::Initial,
        Outcome::Enrolled,
    )
    .unwrap();
    set(
        &mut s,
        call,
        "Aluno 04",
        EntryKind::Initial,
        Outcome::Enrolled,
    )
    .unwrap();
    for name in ["Aluno 03", "Aluno 04"] {
        let id = reg_id(&s, name);
        s.offer_promotion(call, id).unwrap();
        s.set_outcome(call, id, EntryKind::Promotion, Outcome::Declined)
            .unwrap();
    }
    // Recusa é definitiva: ninguém mais pode subir.
    assert!(s.promotion_options(call).unwrap()[0].eligible.is_empty());
    assert!(matches!(
        s.offer_promotion(call, reg_id(&s, "Aluno 03")),
        Err(Error::PromotionNotAllowed)
    ));
    assert_eq!(reg(&s, "Aluno 03").semester(), Some(2));
    s.close_call(call).unwrap();

    let plan = s.preview_call().unwrap();
    let c = &plan.courses[0];
    assert_eq!(c.vacancies, [1, 0]);
    assert_eq!(
        c.waitlist1
            .iter()
            .map(|r| r.candidate.name.as_str())
            .collect::<Vec<_>>(),
        ["Aluno 05"]
    );
    assert!(c.promotions.is_empty());
}

/// Fechar o 1º semestre: ninguém sobe e a lista de espera só vai para o 2º.
#[test]
fn closed_first_semester_sends_waitlist_only_to_second() {
    let mut s = sisu_with("approved_promotion.csv", Some("waitlist_promotion.csv"));
    let call = first_call(&s);
    set(
        &mut s,
        call,
        "Aluno 01",
        EntryKind::Initial,
        Outcome::Enrolled,
    )
    .unwrap();
    set(
        &mut s,
        call,
        "Aluno 02",
        EntryKind::Initial,
        Outcome::Absent,
    )
    .unwrap();
    set(
        &mut s,
        call,
        "Aluno 03",
        EntryKind::Initial,
        Outcome::Absent,
    )
    .unwrap();
    set(
        &mut s,
        call,
        "Aluno 04",
        EntryKind::Initial,
        Outcome::Enrolled,
    )
    .unwrap();

    // Sem fechar, a vaga do 1º iria primeiro para o aluno do 2º.
    assert!(matches!(
        s.close_semester(1),
        Err(Error::CannotCloseSemesterWithOpenCall)
    ));
    s.close_call(call).unwrap();
    let plan = s.preview_call().unwrap();
    assert_eq!(plan.courses[0].vacancies, [1, 1]);
    let invited: Vec<&str> = plan.courses[0]
        .promotions
        .iter()
        .map(|r| r.candidate.name.as_str())
        .collect();
    assert_eq!(invited, ["Aluno 04"]);
    assert_eq!(plan.waitlist(1), 0);

    s.close_semester(1).unwrap();
    let plan = s.preview_call().unwrap();
    assert_eq!(plan.courses[0].vacancies, [0, 1]);
    assert_eq!(plan.waitlist(1), 0);
    assert_eq!(plan.waitlist(2), 1);
    let call2 = s.create_call().unwrap();
    // Com o 1º fechado não há adiantamento.
    assert!(s.promotion_options(call2.id).unwrap().is_empty());
    assert!(matches!(
        s.offer_promotion(call2.id, reg_id(&s, "Aluno 04")),
        Err(Error::FirstSemesterClosed)
    ));

    // Desfazer na ordem: o semestre não reabre enquanto houver chamada depois.
    assert!(matches!(
        s.reopen_semester(1),
        Err(Error::CannotReopenSemesterWithLaterCalls)
    ));
    s.delete_call(call2.id).unwrap();
    s.reopen_semester(1).unwrap();
    assert_eq!(s.preview_call().unwrap().courses[0].vacancies, [1, 1]);
}

/// Fechar o 2º semestre: ninguém do 2º é convidado a subir, porque a vaga
/// que ele deixaria lá não seria preenchida; a espera fica com a vaga do 1º.
#[test]
fn closed_second_semester_stops_invitations() {
    let mut s = sisu_with("approved_promotion.csv", Some("waitlist_promotion.csv"));
    let call = first_call(&s);
    for (name, outcome) in [
        ("Aluno 01", Outcome::Enrolled),
        ("Aluno 02", Outcome::Absent),
        ("Aluno 03", Outcome::Absent),
        ("Aluno 04", Outcome::Enrolled),
    ] {
        set(&mut s, call, name, EntryKind::Initial, outcome).unwrap();
    }
    s.close_call(call).unwrap();
    // Com os dois abertos, a vaga do 1º vai primeiro para o aluno do 2º.
    let plan = s.preview_call().unwrap();
    assert_eq!(plan.promotions(), 1);

    s.close_semester(2).unwrap();
    let plan = s.preview_call().unwrap();
    assert_eq!(plan.courses[0].vacancies, [1, 0]);
    assert_eq!(plan.promotions(), 0);
    assert_eq!(plan.waitlist(1), 1);
    assert_eq!(plan.waitlist(2), 0);

    let call2 = s.create_call().unwrap();
    assert!(s.promotion_options(call2.id).unwrap().is_empty());
    assert!(matches!(
        s.offer_promotion(call2.id, reg_id(&s, "Aluno 04")),
        Err(Error::SecondSemesterClosed)
    ));
}

#[test]
fn next_call_invites_second_semester_and_withdraw() {
    let mut s = sisu_with("approved_promotion.csv", Some("waitlist_promotion.csv"));
    let call = first_call(&s);
    let ids: Vec<(i64, EntryKind)> = s
        .registrations()
        .unwrap()
        .iter()
        .filter(|r| r.selection_kind == SelectionKind::Approved)
        .map(|r| (r.id, EntryKind::Initial))
        .collect();
    s.set_outcomes(call, &ids, Outcome::Enrolled).unwrap();
    s.close_call(call).unwrap();
    assert!(matches!(s.create_call(), Err(Error::AllCoursesFull)));
    s.reopen_call(call).unwrap();
    set(
        &mut s,
        call,
        "Aluno 01",
        EntryKind::Initial,
        Outcome::Absent,
    )
    .unwrap();
    s.close_call(call).unwrap();

    // A vaga do 1º vai primeiro para o aluno do 2º mais bem classificado; a
    // lista de espera não é convocada.
    let call2 = s.create_call().unwrap();
    let a3 = reg_id(&s, "Aluno 03");
    assert_eq!(
        s.registration(a3).unwrap().history.last().unwrap().kind,
        EntryKind::Promotion
    );
    assert_eq!(reg(&s, "Aluno 05").status(), RegistrationStatus::Waitlisted);
    // Desfazer o convite libera a vaga, e o operador pode convidar outro.
    s.withdraw_promotion(call2.id, a3).unwrap();
    let a4 = reg_id(&s, "Aluno 04");
    s.offer_promotion(call2.id, a4).unwrap();
    s.set_outcome(call2.id, a4, EntryKind::Promotion, Outcome::Enrolled)
        .unwrap();
    assert_eq!(reg(&s, "Aluno 04").semester(), Some(1));
    s.withdraw_promotion(call2.id, a4).unwrap();
    assert_eq!(reg(&s, "Aluno 04").semester(), Some(2));
    // Excluir a chamada desfaz tudo o que ela fez.
    s.offer_promotion(call2.id, a4).unwrap();
    s.delete_call(call2.id).unwrap();
    assert_eq!(s.registration(a3).unwrap().history.len(), 1);
    assert_eq!(s.registration(a4).unwrap().history.len(), 1);
}

#[test]
fn promotion_requires_enrolled_second_semester_student() {
    let mut s = sisu_with("approved_promotion.csv", None);
    let call = first_call(&s);
    set(
        &mut s,
        call,
        "Aluno 01",
        EntryKind::Initial,
        Outcome::Absent,
    )
    .unwrap();
    // Aluno 03 ainda está só convocado.
    assert!(matches!(
        s.offer_promotion(call, reg_id(&s, "Aluno 03")),
        Err(Error::PromotionNotAllowed)
    ));
    // Aluno 02 é do 1º semestre.
    set(
        &mut s,
        call,
        "Aluno 02",
        EntryKind::Initial,
        Outcome::Enrolled,
    )
    .unwrap();
    assert!(matches!(
        s.offer_promotion(call, reg_id(&s, "Aluno 02")),
        Err(Error::PromotionNotAllowed)
    ));
    assert!(matches!(
        s.offer_promotion(call, 9999),
        Err(Error::RegistrationNotFound)
    ));
}

#[test]
fn call_guards() {
    let mut s = sisu_with("approved_promotion.csv", Some("waitlist_promotion.csv"));
    let call = first_call(&s);
    assert!(matches!(s.preview_call(), Err(Error::OpenCallExists)));
    assert!(matches!(
        s.delete_call(call),
        Err(Error::CannotDeleteFirstCall)
    ));
    set(
        &mut s,
        call,
        "Aluno 01",
        EntryKind::Initial,
        Outcome::Absent,
    )
    .unwrap();
    for n in ["Aluno 02", "Aluno 03", "Aluno 04"] {
        set(&mut s, call, n, EntryKind::Initial, Outcome::Enrolled).unwrap();
    }
    s.close_call(call).unwrap();
    let call2 = s.create_call().unwrap();
    assert!(matches!(
        s.reopen_call(call),
        Err(Error::CannotReopenCallWithLaterCalls)
    ));
    set(
        &mut s,
        call2.id,
        "Aluno 03",
        EntryKind::Promotion,
        Outcome::Enrolled,
    )
    .unwrap();
    s.close_call(call2.id).unwrap();
    assert!(matches!(
        s.delete_call(call2.id),
        Err(Error::CannotDeleteClosedCall)
    ));
    s.close_semester(2).unwrap();
    assert!(matches!(
        s.reopen_call(call2.id),
        Err(Error::SemesterClosedAfterCall)
    ));
    s.close_semester(1).unwrap();
    assert!(matches!(s.preview_call(), Err(Error::AllSemestersClosed)));
    assert!(matches!(
        s.close_semester(1),
        Err(Error::SemesterAlreadyClosed)
    ));
    assert!(matches!(s.close_semester(3), Err(Error::InvalidSemester)));
    s.reopen_semester(2).unwrap();
    assert!(matches!(
        s.reopen_semester(2),
        Err(Error::SemesterNotClosed)
    ));
}

#[test]
fn no_candidates_to_call() {
    let mut s = sisu_with("approved_promotion.csv", None);
    let call = first_call(&s);
    set(
        &mut s,
        call,
        "Aluno 01",
        EntryKind::Initial,
        Outcome::Absent,
    )
    .unwrap();
    set(
        &mut s,
        call,
        "Aluno 02",
        EntryKind::Initial,
        Outcome::Enrolled,
    )
    .unwrap();
    // Ninguém matriculado no 2º para subir e ninguém na lista de espera.
    for n in ["Aluno 03", "Aluno 04"] {
        set(&mut s, call, n, EntryKind::Initial, Outcome::Absent).unwrap();
    }
    s.close_call(call).unwrap();
    assert!(matches!(s.create_call(), Err(Error::NoCandidatesToCall)));
    assert!(s.calls().unwrap().len() == 1);
}

#[test]
fn delete_selection_guards() {
    let mut s = sisu_with("approved_promotion.csv", Some("waitlist_promotion.csv"));
    assert!(matches!(
        s.delete_selection(SelectionKind::Approved),
        Err(Error::CannotDeleteApprovedWithWaitlist)
    ));
    s.delete_selection(SelectionKind::Waitlist).unwrap();
    assert!(
        s.registrations()
            .unwrap()
            .iter()
            .all(|r| r.selection_kind == SelectionKind::Approved)
    );
    let call = first_call(&s);
    set(
        &mut s,
        call,
        "Aluno 01",
        EntryKind::Initial,
        Outcome::Enrolled,
    )
    .unwrap();
    assert!(matches!(
        s.delete_selection(SelectionKind::Approved),
        Err(Error::SelectionHasModifiedEntries)
    ));
    set(
        &mut s,
        call,
        "Aluno 01",
        EntryKind::Initial,
        Outcome::Pending,
    )
    .unwrap();
    s.delete_selection(SelectionKind::Approved).unwrap();
    assert!(s.registrations().unwrap().is_empty());
    assert!(s.calls().unwrap().is_empty());
    assert!(s.courses().unwrap().is_empty());
    assert!(matches!(
        s.delete_selection(SelectionKind::Approved),
        Err(Error::SelectionNotFound)
    ));
    // Pode importar de novo.
    s.load_selection(SelectionKind::Approved, 2027, &data("approved_small.csv"))
        .unwrap();
}

#[test]
fn waitlist_cannot_be_deleted_after_being_called() {
    let mut s = sisu_with("approved_promotion.csv", Some("waitlist_promotion.csv"));
    let call = first_call(&s);
    set(
        &mut s,
        call,
        "Aluno 01",
        EntryKind::Initial,
        Outcome::Absent,
    )
    .unwrap();
    for (n, outcome) in [
        ("Aluno 02", Outcome::Enrolled),
        ("Aluno 03", Outcome::Absent),
        ("Aluno 04", Outcome::Enrolled),
    ] {
        set(&mut s, call, n, EntryKind::Initial, outcome).unwrap();
    }
    s.close_call(call).unwrap();
    // Aluno 04 é convidado a subir; a vaga do 2º vai para a lista de espera.
    s.create_call().unwrap();
    assert!(matches!(
        s.delete_selection(SelectionKind::Waitlist),
        Err(Error::WaitlistAlreadyCalled)
    ));
}

#[test]
fn reports_and_export() {
    let mut s = sisu_with("approved_small.csv", Some("waitlist_small.csv"));
    let call = first_call(&s);
    let dir = tempfile::tempdir().unwrap();
    for list in CallList::ALL {
        for slot in TimeSlot::ALL {
            let p = dir
                .path()
                .join(format!("{}-{}.pdf", list.file_stem(), slot.as_str()));
            reports::write_call_list(&s, list, call, slot, 1, &p).unwrap();
            assert!(std::fs::read(&p).unwrap().starts_with(b"%PDF-"));
        }
    }
    let doc =
        reports::call_list_document(&s, CallList::Website, call, TimeSlot::Morning, 1).unwrap();
    assert!(!doc.landscape);
    assert_eq!(
        doc.header[1].cols[0].1.text,
        "CHAMADA REGULAR - 2026 - 1o. Semestre"
    );
    assert_eq!(doc.header[3].cols[0].1.text, "TURNO: MATUTINO");
    // Matutino tem 10 vagas (5 por semestre): os três aprovados são do 1º.
    let names: Vec<String> = doc.blocks[0].rows[2..]
        .iter()
        .map(|r| r.cols[1].1.text.clone())
        .collect();
    assert_eq!(names, ["João Silva", "Maria Santos", "Carlos Ferreira"]);
    assert_eq!(doc.blocks[0].rows[2].cols[2].1.text, "900,00");

    set(
        &mut s,
        call,
        "João Silva",
        EntryKind::Initial,
        Outcome::Enrolled,
    )
    .unwrap();
    let att = reports::attendance_document(&s, TimeSlot::Morning, 1).unwrap();
    assert_eq!(
        att.header[0].cols[0].1.text,
        format!(
            "LISTA DE PRESENÇA - {} 2026.1",
            s.selection(SelectionKind::Approved)
                .unwrap()
                .unwrap()
                .institution
        )
    );
    assert_eq!(att.blocks.len(), 1);
    assert_eq!(att.blocks[0].rows.len(), 3);

    let csv_path = dir.path().join("matriculados.csv");
    reports::write_enrolled_csv(&s, &csv_path).unwrap();
    let text = std::fs::read_to_string(&csv_path).unwrap();
    let mut lines = text.lines();
    assert!(lines.next().unwrap().starts_with("CPF,NOME,NOME_SOCIAL"));
    let row = lines.next().unwrap();
    assert!(
        row.contains("João Silva")
            && row.contains("Matriculado")
            && row.contains("Matutino")
            && row.ends_with(",1")
    );
    assert!(lines.next().is_none());
}

#[test]
fn backup_restore_and_destroy() {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("sisu.db");
    let backup_path = dir.path().join("backup.db");
    let mut s = Sisu::open(&db_path).unwrap();
    s.load_selection(SelectionKind::Approved, 2026, &data("approved_small.csv"))
        .unwrap();
    s.backup(&backup_path).unwrap();
    // Backup por cima de um arquivo existente também funciona.
    s.backup(&backup_path).unwrap();
    s.delete_selection(SelectionKind::Approved).unwrap();
    assert!(s.registrations().unwrap().is_empty());
    s.restore(&backup_path).unwrap();
    assert_eq!(s.registrations().unwrap().len(), 5);

    // Restaurar algo que não é backup é recusado e não altera nada.
    let legacy = dir.path().join("go.db");
    rusqlite::Connection::open(&legacy)
        .unwrap()
        .execute_batch("CREATE TABLE schema_migrations (version INTEGER, dirty INTEGER);")
        .unwrap();
    assert!(matches!(s.restore(&legacy), Err(Error::LegacyDatabase(_))));
    let junk = dir.path().join("junk.db");
    std::fs::write(&junk, b"not a database").unwrap();
    assert!(s.restore(&junk).is_err());
    assert_eq!(s.registrations().unwrap().len(), 5);

    // O próprio banco não pode ser destino nem origem; nada muda.
    assert!(matches!(s.backup(&db_path), Err(Error::BackupIsDatabase)));
    let wal = dir.path().join("sisu.db-wal");
    assert!(matches!(s.backup(&wal), Err(Error::BackupIsDatabase)));
    let same_via_dot = dir.path().join(".").join("sisu.db");
    assert!(matches!(
        s.backup(&same_via_dot),
        Err(Error::BackupIsDatabase)
    ));
    assert!(matches!(s.restore(&db_path), Err(Error::BackupIsDatabase)));
    assert_eq!(s.registrations().unwrap().len(), 5);
    s.delete_selection(SelectionKind::Approved).unwrap();
    assert!(s.registrations().unwrap().is_empty());

    // Um backup que falha no meio não apaga o anterior nem deixa lixo.
    let missing_dir = dir.path().join("nao-existe").join("b.db");
    assert!(s.backup(&missing_dir).is_err());
    s.restore(&backup_path).unwrap();
    assert_eq!(s.registrations().unwrap().len(), 5);
    let leftovers: Vec<_> = std::fs::read_dir(dir.path())
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_name().to_string_lossy().ends_with(".sisu-tmp"))
        .collect();
    assert!(leftovers.is_empty());

    s.destroy().unwrap();
    assert!(!db_path.exists());
    // Reabrir cria um banco vazio.
    let s = Sisu::open(&db_path).unwrap();
    assert!(s.registrations().unwrap().is_empty());
}

#[test]
fn same_person_in_both_lists_is_one_candidate() {
    let dir = tempfile::tempdir().unwrap();
    let approved = std::fs::read_to_string(data("approved_promotion.csv")).unwrap();
    let waitlist = std::fs::read_to_string(data("waitlist_promotion.csv")).unwrap();
    // Aluno 05 na espera passa a ter o CPF e a inscrição do Aluno 01.
    let waitlist = waitlist
        .replace("300000000005", "300000000001")
        .replace("90000000005", "90000000001");
    std::fs::write(dir.path().join("a.csv"), approved).unwrap();
    std::fs::write(dir.path().join("w.csv"), waitlist).unwrap();
    let mut s = Sisu::open_in_memory().unwrap();
    s.load_selection(SelectionKind::Approved, 2026, &dir.path().join("a.csv"))
        .unwrap();
    s.load_selection(SelectionKind::Waitlist, 2026, &dir.path().join("w.csv"))
        .unwrap();
    let regs = s.registrations().unwrap();
    let same: Vec<&Registration> = regs
        .iter()
        .filter(|r| r.candidate.cpf == "90000000001")
        .collect();
    assert_eq!(same.len(), 2);
    assert_eq!(same[0].candidate.id, same[1].candidate.id);
    // Excluir a espera mantém o candidato da lista de aprovados.
    s.delete_selection(SelectionKind::Waitlist).unwrap();
    assert_eq!(
        s.registrations()
            .unwrap()
            .iter()
            .filter(|r| r.candidate.cpf == "90000000001")
            .count(),
        1
    );
}

/// O arquivo de exemplo da versão em Go (cabeçalho com vírgulas, linhas
/// terminadas só em `\r`, BOM e campos entre aspas com `;`) continua sendo lido.
#[test]
fn reads_the_go_version_sample_file() {
    let parsed = sisu_core::csv_import::parse_file(
        &data("go_mock_data_mini.csv"),
        SelectionKind::Approved,
        2026,
    )
    .unwrap();
    assert_eq!(parsed.registrations.len(), 4);
    let first = &parsed.registrations[0];
    assert_eq!(first.candidate.name, "Crysta Radborn");
    assert_eq!(first.candidate.cpf, "72503459660");
    assert_eq!(parsed.institution, "FAETERJ-Rio");
    assert_eq!(parsed.degree, "ANÁLISE E DESENVOLVIMENTO DE SISTEMAS");
    assert!(
        first
            .quota
            .starts_with("com deficiência ou filhos de policiais militares; bombeiros")
    );
}

/// Reescreve classificação e nota de alguns alunos de um CSV de teste.
fn rewrite_ranks(file: &str, changes: &[(&str, &str, &str)]) -> String {
    let text = std::fs::read_to_string(data(file)).unwrap();
    let mut lines = text.lines();
    let header: Vec<&str> = lines.next().unwrap().split(',').collect();
    let col = |name: &str| header.iter().position(|h| *h == name).unwrap();
    let (name_col, score_col, rank_col) = (
        col("NO_INSCRITO"),
        col("NU_NOTA_CANDIDATO"),
        col("NU_CLASSIFICACAO"),
    );
    let mut out = vec![header.join(",")];
    for line in lines {
        let mut cells: Vec<String> = line.split(';').map(str::to_owned).collect();
        if let Some((_, rank, score)) = changes.iter().find(|c| c.0 == cells[name_col]) {
            cells[rank_col] = (*rank).to_owned();
            cells[score_col] = (*score).to_owned();
        }
        out.push(cells.join(";"));
    }
    out.join("\n") + "\n"
}

/// Quem pode subir: os aprovados vêm antes da lista de espera, porque as
/// classificações das duas listas não se comparam.
#[test]
fn promotion_lists_approved_before_waitlist() {
    let dir = tempfile::tempdir().unwrap();
    let waitlist = rewrite_ranks(
        "waitlist_promotion.csv",
        &[
            ("Aluno 05", "1", "690.0"),
            ("Aluno 06", "2", "680.0"),
            ("Aluno 07", "3", "670.0"),
            ("Aluno 08", "4", "660.0"),
        ],
    );
    std::fs::write(dir.path().join("w.csv"), waitlist).unwrap();
    let mut s = Sisu::open_in_memory().unwrap();
    s.load_selection(
        SelectionKind::Approved,
        2026,
        &data("approved_promotion.csv"),
    )
    .unwrap();
    s.load_selection(SelectionKind::Waitlist, 2026, &dir.path().join("w.csv"))
        .unwrap();

    let call = first_call(&s);
    for (name, outcome) in [
        ("Aluno 01", Outcome::Absent),
        ("Aluno 02", Outcome::Enrolled),
        ("Aluno 03", Outcome::Enrolled),
        ("Aluno 04", Outcome::Absent),
    ] {
        set(&mut s, call, name, EntryKind::Initial, outcome).unwrap();
    }
    s.close_call(call).unwrap();

    // A vaga do 1º vai para o Aluno 03 (convite); a do 2º, para o Aluno 05.
    let call2 = s.create_call().unwrap().id;
    let a3 = reg_id(&s, "Aluno 03");
    assert_eq!(reg(&s, "Aluno 05").semester(), Some(2));
    set(
        &mut s,
        call2,
        "Aluno 05",
        EntryKind::Waitlist,
        Outcome::Enrolled,
    )
    .unwrap();
    // Sem o convite, os dois do 2º podem subir. Aluno 05 é o 1º da espera e
    // Aluno 03 o 3º dos aprovados: o aprovado vem primeiro.
    s.withdraw_promotion(call2, a3).unwrap();
    let options = s.promotion_options(call2).unwrap();
    let eligible: Vec<&str> = options[0]
        .eligible
        .iter()
        .map(|r| r.candidate.name.as_str())
        .collect();
    assert_eq!(eligible, ["Aluno 03", "Aluno 05"]);
    // A lista de presença do 2º semestre segue a mesma ordem.
    let enrolled: Vec<String> = s
        .enrolled(TimeSlot::Morning, 2)
        .unwrap()
        .into_iter()
        .map(|r| r.candidate.name)
        .collect();
    assert_eq!(enrolled, ["Aluno 03", "Aluno 05"]);
    // E a próxima chamada convida na mesma ordem.
    s.close_call(call2).unwrap();
    let plan = s.preview_call().unwrap();
    let invited: Vec<&str> = plan.courses[0]
        .promotions
        .iter()
        .map(|r| r.candidate.name.as_str())
        .collect();
    assert_eq!(invited, ["Aluno 03"]);
}

/// Pedido do Gus (17/12): as vagas livres do 1º semestre vão primeiro, como
/// convite, a quem está matriculado no 2º; a lista de espera só fica com o
/// que sobra. Quem recusa não é convidado de novo, e aí a espera preenche o 1º.
#[test]
fn next_call_offers_first_semester_seats_to_second_semester_first() {
    let mut s = sisu_with("approved_promotion.csv", Some("waitlist_promotion.csv"));
    let call = first_call(&s);
    for (name, outcome) in [
        ("Aluno 01", Outcome::Absent),
        ("Aluno 02", Outcome::Absent),
        ("Aluno 03", Outcome::Enrolled),
        ("Aluno 04", Outcome::Enrolled),
    ] {
        set(&mut s, call, name, EntryKind::Initial, outcome).unwrap();
    }
    s.close_call(call).unwrap();

    let plan = s.preview_call().unwrap();
    let c = &plan.courses[0];
    assert_eq!(c.vacancies, [2, 0]);
    let invited: Vec<&str> = c
        .promotions
        .iter()
        .map(|r| r.candidate.name.as_str())
        .collect();
    assert_eq!(invited, ["Aluno 03", "Aluno 04"]);
    assert_eq!(plan.waitlist(1), 0);
    assert_eq!(plan.total(), 2);

    let call2 = s.create_call().unwrap().id;
    // Os convites reservam as vagas: não dá para convidar mais ninguém.
    assert!(s.promotion_options(call2).unwrap().is_empty());
    // Ainda pendentes, impedem fechar a chamada.
    assert!(matches!(
        s.close_call(call2),
        Err(Error::CallHasPendingEntries)
    ));
    set(
        &mut s,
        call2,
        "Aluno 03",
        EntryKind::Promotion,
        Outcome::Enrolled,
    )
    .unwrap();
    set(
        &mut s,
        call2,
        "Aluno 04",
        EntryKind::Promotion,
        Outcome::Declined,
    )
    .unwrap();
    assert_eq!(reg(&s, "Aluno 03").semester(), Some(1));
    assert_eq!(reg(&s, "Aluno 04").semester(), Some(2));
    s.close_call(call2).unwrap();

    // Chamada 3: a vaga recusada no 1º e a liberada no 2º vão para a espera.
    let plan = s.preview_call().unwrap();
    let c = &plan.courses[0];
    assert_eq!(c.vacancies, [1, 1]);
    assert!(c.promotions.is_empty());
    let names = |list: &[Registration]| {
        list.iter()
            .map(|r| r.candidate.name.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(names(&c.waitlist1), ["Aluno 05"]);
    assert_eq!(names(&c.waitlist2), ["Aluno 06"]);
}

/// As listas da chamada põem os convidados do 2º num bloco próprio, depois da
/// lista de espera da cota, para não se misturarem à ordem dela. Retirar um
/// convite não é recusa: o aluno é convidado de novo na chamada seguinte.
#[test]
fn call_lists_keep_second_semester_invitees_apart() {
    let mut s = sisu_with("approved_promotion.csv", Some("waitlist_promotion.csv"));
    let call = first_call(&s);
    for (name, outcome) in [
        ("Aluno 01", Outcome::Absent),
        ("Aluno 02", Outcome::Absent),
        ("Aluno 03", Outcome::Enrolled),
        ("Aluno 04", Outcome::Absent),
    ] {
        set(&mut s, call, name, EntryKind::Initial, outcome).unwrap();
    }
    s.close_call(call).unwrap();
    // 1º: duas vagas, uma para o Aluno 03 (convite) e outra para a espera.
    let call2 = s.create_call().unwrap().id;

    let names = |g: &reports::CallListGroup| {
        g.registrations
            .iter()
            .map(|r| r.candidate.name.clone())
            .collect::<Vec<_>>()
    };
    let groups = reports::call_list_groups(&s, call2, TimeSlot::Morning, 1).unwrap();
    assert_eq!(groups.len(), 2);
    assert!(!groups[0].invited);
    assert_eq!(names(&groups[0]), ["Aluno 05"]);
    assert!(groups[1].invited);
    assert_eq!(names(&groups[1]), ["Aluno 03"]);
    assert!(groups[1].title().contains("convidados a antecipar"));

    // O PDF do site segue os mesmos blocos: a ordem da espera começa em 1.
    let doc =
        reports::call_list_document(&s, CallList::Website, call2, TimeSlot::Morning, 1).unwrap();
    assert_eq!(
        doc.header[1].cols[0].1.text,
        "LISTA DE ESPERA 1 - 2026 - 1o. Semestre"
    );
    assert_eq!(doc.blocks.len(), 2);
    assert_eq!(doc.blocks[0].rows[2].cols[0].1.text, "1");
    assert_eq!(doc.blocks[0].rows[2].cols[1].1.text, "Aluno 05");
    assert!(
        doc.blocks[1].rows[0].cols[0]
            .1
            .text
            .contains("convidados a antecipar")
    );
    assert_eq!(doc.blocks[1].rows[2].cols[1].1.text, "Aluno 03");
    // O 2º semestre só tem a espera.
    let s2 = reports::call_list_groups(&s, call2, TimeSlot::Morning, 2).unwrap();
    assert_eq!(s2.len(), 1);
    assert_eq!(names(&s2[0]), ["Aluno 06"]);

    // Retirado, o convite sai da lista.
    let a3 = reg_id(&s, "Aluno 03");
    s.withdraw_promotion(call2, a3).unwrap();
    let groups = reports::call_list_groups(&s, call2, TimeSlot::Morning, 1).unwrap();
    assert_eq!(groups.len(), 1);
    assert!(!groups[0].invited);

    // E o aluno volta a ser convidado na próxima chamada.
    for name in ["Aluno 05", "Aluno 06"] {
        set(&mut s, call2, name, EntryKind::Waitlist, Outcome::Enrolled).unwrap();
    }
    s.close_call(call2).unwrap();
    let plan = s.preview_call().unwrap();
    let invited: Vec<&str> = plan.courses[0]
        .promotions
        .iter()
        .map(|r| r.candidate.name.as_str())
        .collect();
    assert_eq!(invited, ["Aluno 03"]);
}
