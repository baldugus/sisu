//! Candidatos: todas as inscrições, com busca e filtros.

use std::rc::Rc;

use gpui_kit::component::{
    ActiveTheme as _,
    input::{Input, InputEvent, InputState},
};
use gpui_kit::*;
use sisu_core::{Registration, RegistrationStatus, SelectionKind, TimeSlot};

use crate::app::SisuApp;
use crate::pages::registration;
use crate::ui;

pub struct State {
    pub search: Entity<InputState>,
    pub list: Option<SelectionKind>,
    pub slot: Option<TimeSlot>,
    pub status: Option<RegistrationStatus>,
    _subscription: Subscription,
}

impl State {
    pub fn new(window: &mut Window, cx: &mut Context<SisuApp>) -> Self {
        let search = cx
            .new(|cx| InputState::new(window, cx).placeholder("Buscar por nome, CPF ou inscrição"));
        let sub = cx.subscribe(&search, |_, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        });
        State {
            search,
            list: None,
            slot: None,
            status: None,
            _subscription: sub,
        }
    }
}

/// Texto sem acentos e em minúsculas, para a busca.
pub fn fold(s: &str) -> String {
    s.chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            c => c,
        })
        .collect()
}

pub fn matches_query(r: &Registration, query: &str) -> bool {
    if query.is_empty() {
        return true;
    }
    let digits: String = query.chars().filter(char::is_ascii_digit).collect();
    if !digits.is_empty()
        && digits.len()
            == query
                .chars()
                .filter(|c| !c.is_whitespace() && *c != '.' && *c != '-')
                .count()
    {
        return r.candidate.cpf.contains(&digits) || r.enrollment_id.contains(&digits);
    }
    fold(&r.candidate.name).contains(query) || fold(&r.candidate.social_name).contains(query)
}

pub fn render(app: &mut SisuApp, _window: &mut Window, cx: &mut Context<SisuApp>) -> AnyElement {
    let st = &app.candidates;
    let query = fold(st.search.read(cx).value().trim());
    let mut rows: Vec<Registration> = app
        .data
        .registrations
        .iter()
        .filter(|r| st.list.is_none_or(|k| r.selection_kind == k))
        .filter(|r| st.slot.is_none_or(|s| r.course.time_slot == s))
        .filter(|r| st.status.is_none_or(|s| r.status() == s))
        .filter(|r| matches_query(r, &query))
        .cloned()
        .collect();
    rows.sort_by(|a, b| {
        (
            a.selection_kind != SelectionKind::Approved,
            a.course.time_slot,
            &a.course.quota,
            a.ranking == 0,
            a.ranking,
            &a.candidate.name,
        )
            .cmp(&(
                b.selection_kind != SelectionKind::Approved,
                b.course.time_slot,
                &b.course.quota,
                b.ranking == 0,
                b.ranking,
                &b.candidate.name,
            ))
    });
    let total = app.data.registrations.len();
    let rows = Rc::new(rows);

    let mut filters = div().flex().flex_wrap().items_center().gap_1();
    filters = filters.child(ui::muted("Lista:", cx).mr_1());
    for (i, (label, value)) in [
        ("Todas", None),
        ("Aprovados", Some(SelectionKind::Approved)),
        ("Espera", Some(SelectionKind::Waitlist)),
    ]
    .into_iter()
    .enumerate()
    {
        filters = filters.child(
            ui::chip(("cand-list", i), label, st.list == value).on_click(cx.listener(
                move |app, _, _, cx| {
                    app.candidates.list = value;
                    cx.notify();
                },
            )),
        );
    }
    filters = filters.child(ui::muted("Turno:", cx).ml_3().mr_1());
    for (i, (label, value)) in [
        ("Todos", None),
        ("Matutino", Some(TimeSlot::Morning)),
        ("Noturno", Some(TimeSlot::Evening)),
    ]
    .into_iter()
    .enumerate()
    {
        filters = filters.child(
            ui::chip(("cand-slot", i), label, st.slot == value).on_click(cx.listener(
                move |app, _, _, cx| {
                    app.candidates.slot = value;
                    cx.notify();
                },
            )),
        );
    }
    filters = filters.child(ui::muted("Situação:", cx).ml_3().mr_1());
    for (i, (label, value)) in [
        ("Todas", None),
        ("Em espera", Some(RegistrationStatus::Waitlisted)),
        ("Convocados", Some(RegistrationStatus::Called)),
        ("Matriculados", Some(RegistrationStatus::Enrolled)),
        ("Faltosos", Some(RegistrationStatus::Absent)),
    ]
    .into_iter()
    .enumerate()
    {
        filters = filters.child(
            ui::chip(("cand-status", i), label, st.status == value).on_click(cx.listener(
                move |app, _, _, cx| {
                    app.candidates.status = value;
                    cx.notify();
                },
            )),
        );
    }

    let head = ui::table_head(cx)
        .child(ui::cell(0.05).child("Class."))
        .child(ui::cell(0.22).child("Nome"))
        .child(ui::cell(0.14).child("CPF"))
        .child(ui::cell(0.1).child("Turno"))
        .child(ui::cell(0.15).child("Modalidade"))
        .child(ui::cell(0.08).child("Nota"))
        .child(ui::cell(0.1).child("Lista"))
        .child(ui::cell(0.16).child("Situação"));

    let list = if rows.is_empty() {
        ui::empty(
            if total == 0 {
                "Nenhuma inscrição. Importe a lista de aprovados em Dados."
            } else {
                "Nenhuma inscrição com esses filtros."
            },
            cx,
        )
        .into_any_element()
    } else {
        let rows2 = rows.clone();
        uniform_list(
            "candidates",
            rows.len(),
            cx.processor(move |_app, range: std::ops::Range<usize>, _window, cx| {
                range
                    .map(|ix| {
                        let r = &rows2[ix];
                        let id = r.id;
                        let semester = r.semester().map(|s| format!(" · {s}º")).unwrap_or_default();
                        ui::table_row(ix, cx)
                            .id(("cand-row", ix))
                            .cursor_pointer()
                            .hover(|s| s.bg(cx.theme().table_hover))
                            .on_click(cx.listener(move |app, _, window, cx| {
                                registration::open(app, id, window, cx)
                            }))
                            .child(ui::cell(0.05).child(if r.ranking > 0 {
                                r.ranking.to_string()
                            } else {
                                "—".into()
                            }))
                            .child(
                                ui::cell(0.22)
                                    .whitespace_nowrap()
                                    .child(r.display_name().to_string()),
                            )
                            .child(ui::cell(0.14).child(r.candidate.cpf.clone()))
                            .child(ui::cell(0.1).child(r.course.time_slot.label()))
                            .child(
                                ui::cell(0.15)
                                    .whitespace_nowrap()
                                    .child(r.course.quota.clone()),
                            )
                            .child(ui::cell(0.08).child(r.composite_score.to_string()))
                            .child(ui::cell(0.1).child(match r.selection_kind {
                                SelectionKind::Approved => "Aprovados",
                                SelectionKind::Waitlist => "Espera",
                            }))
                            .child(
                                ui::cell(0.16)
                                    .flex()
                                    .gap_1()
                                    .child(ui::status_tag(r.status()))
                                    .child(semester),
                            )
                    })
                    .collect::<Vec<_>>()
            }),
        )
        .flex_1()
        .into_any_element()
    };

    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .gap_3()
        .p_5()
        .child(
            div()
                .flex()
                .items_center()
                .gap_3()
                .child(ui::title("Candidatos"))
                .child(ui::muted(format!("{} de {}", rows.len(), total), cx)),
        )
        .child(
            div()
                .max_w(px(420.))
                .child(Input::new(&app.candidates.search).cleanable(true)),
        )
        .child(filters)
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .rounded_md()
                .border_1()
                .border_color(cx.theme().border)
                .overflow_hidden()
                .child(head)
                .child(list),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::fold;

    #[test]
    fn folds_accents() {
        assert_eq!(fold("JOÃO Conceição"), "joao conceicao");
    }
}
