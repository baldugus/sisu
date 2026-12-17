//! Relatórios: listas em PDF das chamadas, lista de presença e CSV dos
//! matriculados.

use gpui_kit::component::{
    Disableable as _,
    button::{Button, ButtonVariants as _},
};
use gpui_kit::*;
use sisu_core::{
    TimeSlot,
    reports::{self, CallList},
};

use crate::app::{SisuApp, Snapshot};
use crate::ui;

pub struct State {
    pub call_id: Option<i64>,
    pub semester: i64,
    pub slot: TimeSlot,
}

impl Default for State {
    fn default() -> Self {
        State {
            call_id: None,
            semester: 1,
            slot: TimeSlot::Morning,
        }
    }
}

impl State {
    /// Escolhe uma chamada que exista (a aberta, ou a última).
    pub fn fix(&mut self, data: &Snapshot) {
        if self.call_id.is_some_and(|id| data.call(id).is_some()) {
            return;
        }
        self.call_id = data.open_call().or(data.calls.last()).map(|c| c.call.id);
    }
}

fn slot_file(slot: TimeSlot) -> &'static str {
    match slot {
        TimeSlot::Morning => "matutino",
        TimeSlot::Evening => "noturno",
    }
}

pub fn render(app: &mut SisuApp, _window: &mut Window, cx: &mut Context<SisuApp>) -> AnyElement {
    let d = &app.data;
    let page = ui::page(cx).child(ui::title("Relatórios"));
    if d.calls.is_empty() {
        return page
            .child(ui::empty(
                "Os relatórios aparecem depois da importação da lista de aprovados.",
                cx,
            ))
            .into_any_element();
    }
    let st = &app.reports;

    let mut call_chips = div()
        .flex()
        .flex_wrap()
        .gap_1()
        .items_center()
        .child(ui::muted("Chamada:", cx).mr_1());
    for c in &d.calls {
        let id = c.call.id;
        call_chips = call_chips.child(
            ui::chip(
                ("rep-call", id as usize),
                c.call.title(),
                st.call_id == Some(id),
            )
            .on_click(cx.listener(move |app, _, _, cx| {
                app.reports.call_id = Some(id);
                cx.notify();
            })),
        );
    }

    let call = st.call_id.and_then(|id| d.call(id)).map(|c| c.call.clone());
    let semester = st.semester;
    let slot = st.slot;

    let mut lists = div().flex().flex_wrap().gap_2();
    for list in CallList::ALL {
        let call = call.clone();
        lists = lists.child(
            Button::new(SharedString::from(format!("rep-{}", list.file_stem())))
                .label(format!("{} (PDF)", list.label()))
                .disabled(call.is_none())
                .on_click(cx.listener(move |app, _, window, cx| {
                    let Some(call) = call.clone() else { return };
                    let name = format!(
                        "{}-chamada{}-{}-{}sem.pdf",
                        list.file_stem(),
                        call.number,
                        slot_file(slot),
                        semester
                    );
                    app.save_file(window, cx, &name, move |app, path, window, cx| {
                        let result = match app.store() {
                            Some(s) => {
                                reports::write_call_list(s, list, call.id, slot, semester, &path)
                            }
                            None => return,
                        };
                        report_result(app, result, &path, window, cx);
                    });
                })),
        );
    }

    let call_card = ui::card(cx)
        .child(ui::subtitle("Listas da chamada"))
        .child(ui::muted(
            "Site: lista pública com nome, nota e inscrição. Matrícula: com espaço para assinatura. E-mail: com o e-mail de cada convocado.",
            cx,
        ))
        .child(call_chips)
        .child(filters(app, "rep-list", cx))
        .child(lists);

    let enrolled = d
        .registrations
        .iter()
        .filter(|r| {
            r.status() == sisu_core::RegistrationStatus::Enrolled
                && r.semester() == Some(semester)
                && r.course.time_slot == slot
        })
        .count();
    let attendance = ui::card(cx)
        .child(ui::subtitle("Lista de presença"))
        .child(ui::muted(
            "Matriculados do semestre e turno escolhidos, com espaço para assinatura.",
            cx,
        ))
        .child(filters(app, "rep-att", cx))
        .child(ui::muted(
            format!(
                "{} nesta seleção.",
                ui::plural(enrolled as i64, "matriculado", "matriculados")
            ),
            cx,
        ))
        .child(
            div().flex().child(
                Button::new("rep-attendance")
                    .label("Lista de presença (PDF)")
                    .on_click(cx.listener(move |app, _, window, cx| {
                        let name = format!("presenca-{}-{}sem.pdf", slot_file(slot), semester);
                        app.save_file(window, cx, &name, move |app, path, window, cx| {
                            let result = match app.store() {
                                Some(s) => reports::write_attendance(s, slot, semester, &path),
                                None => return,
                            };
                            report_result(app, result, &path, window, cx);
                        });
                    })),
            ),
        );

    let total_enrolled = d
        .registrations
        .iter()
        .filter(|r| r.status() == sisu_core::RegistrationStatus::Enrolled)
        .count();
    let csv = ui::card(cx)
        .child(ui::subtitle("Matriculados (CSV)"))
        .child(ui::muted(
            format!(
                "Todos os {} matriculados, dos dois semestres e turnos, com dados pessoais, notas, turno, modalidade e semestre.",
                total_enrolled
            ),
            cx,
        ))
        .child(div().flex().child(Button::new("rep-csv").label("Exportar CSV").primary().on_click(cx.listener(|app, _, window, cx| {
            let year = app.data.approved.as_ref().map(|s| s.year).unwrap_or(0);
            app.save_file(window, cx, &format!("matriculados-{year}.csv"), |app, path, window, cx| {
                let result = match app.store() {
                    Some(s) => reports::write_enrolled_csv(s, &path),
                    None => return,
                };
                report_result(app, result, &path, window, cx);
            });
        }))));

    page.child(call_card)
        .child(attendance)
        .child(csv)
        .into_any_element()
}

fn report_result(
    app: &SisuApp,
    result: sisu_core::Result<()>,
    path: &std::path::Path,
    window: &mut Window,
    cx: &mut Context<SisuApp>,
) {
    match result {
        Ok(()) => app.notify_ok(format!("Arquivo salvo em {}.", path.display()), window, cx),
        Err(err) => app.notify_err(err.to_string(), window, cx),
    }
}

fn filters(app: &SisuApp, prefix: &'static str, cx: &mut Context<SisuApp>) -> Div {
    let st = &app.reports;
    let mut sem_chips = div()
        .flex()
        .gap_1()
        .items_center()
        .child(ui::muted("Semestre:", cx).mr_1());
    for s in [1i64, 2] {
        sem_chips = sem_chips.child(
            ui::chip(
                SharedString::from(format!("{prefix}-sem-{s}")),
                format!("{s}º"),
                st.semester == s,
            )
            .on_click(cx.listener(move |app, _, _, cx| {
                app.reports.semester = s;
                cx.notify();
            })),
        );
    }
    let mut slot_chips = div()
        .flex()
        .gap_1()
        .items_center()
        .child(ui::muted("Turno:", cx).mr_1());
    for slot in TimeSlot::ALL {
        slot_chips = slot_chips.child(
            ui::chip(
                SharedString::from(format!("{prefix}-slot-{}", slot.as_str())),
                slot.label(),
                st.slot == slot,
            )
            .on_click(cx.listener(move |app, _, _, cx| {
                app.reports.slot = slot;
                cx.notify();
            })),
        );
    }
    div()
        .flex()
        .flex_wrap()
        .gap_4()
        .child(sem_chips)
        .child(slot_chips)
}
