//! Chamada: a lista de convocados de uma chamada, separada por semestre e
//! agrupada por curso, com o registro de matrícula/falta e o adiantamento de
//! alunos do 2º semestre para vagas livres do 1º.

use std::collections::BTreeSet;
use std::rc::Rc;

use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, IconName, Sizable as _, WindowExt as _,
    button::{Button, ButtonVariants as _},
    checkbox::Checkbox,
    input::{Input, InputEvent, InputState},
    tag::Tag,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use sisu_core::{
    CallEntryDetail, CallStatus, Course, EntryKind, Outcome, PromotionOptions, SelectionKind,
    TimeSlot,
};

use crate::app::{Page, SisuApp, small_button};
use crate::pages::{candidates::fold, candidates::matches_query, registration};
use crate::ui;

pub struct State {
    pub semester: i64,
    pub search: Entity<InputState>,
    pub slot: Option<TimeSlot>,
    pub outcome: Option<Outcome>,
    pub sort_by_name: bool,
    pub selected: BTreeSet<i64>,
    _subscription: Subscription,
}

impl State {
    pub fn new(window: &mut Window, cx: &mut Context<SisuApp>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Buscar por nome ou CPF"));
        let sub = cx.subscribe(&search, |_, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        });
        State {
            semester: 1,
            search,
            slot: None,
            outcome: None,
            sort_by_name: false,
            selected: BTreeSet::new(),
            _subscription: sub,
        }
    }

    pub fn reset(&mut self) {
        self.semester = 1;
        self.slot = None;
        self.outcome = None;
        self.selected.clear();
    }

    /// Mantém selecionadas só as convocações que ainda existem.
    pub fn retain_selection(&mut self, entries: &[CallEntryDetail]) {
        self.selected.retain(|id| {
            entries
                .iter()
                .any(|e| e.entry.registration_id == *id && e.entry.kind != EntryKind::Promotion)
        });
    }
}

/// Uma linha da lista: o cabeçalho de um curso ou uma convocação.
#[allow(clippy::large_enum_variant)]
enum Row {
    Course {
        course: Course,
        seats: i64,
        occupied: i64,
        promotion: Option<PromotionOptions>,
    },
    Entry(CallEntryDetail),
}

pub fn render(
    app: &mut SisuApp,
    call_id: i64,
    _window: &mut Window,
    cx: &mut Context<SisuApp>,
) -> AnyElement {
    let Some(summary) = app.data.call(call_id).cloned() else {
        return ui::empty("Chamada não encontrada.", cx).into_any_element();
    };
    let call = summary.call.clone();
    let is_open = call.status == CallStatus::Calling;
    let st = &app.call_view;
    let semester = st.semester;
    let query = fold(st.search.read(cx).value().trim());
    let first_closed = app.data.semester(1).is_some_and(|s| s.is_closed());
    let second_closed = app.data.semester(2).is_some_and(|s| s.is_closed());

    // Linhas do semestre escolhido, agrupadas por curso.
    let mut entries: Vec<CallEntryDetail> = app
        .data
        .call_entries
        .iter()
        .filter(|e| e.entry.semester == semester)
        .filter(|e| st.slot.is_none_or(|s| e.registration.course.time_slot == s))
        .filter(|e| st.outcome.is_none_or(|o| e.entry.outcome == o))
        .filter(|e| matches_query(&e.registration, &query))
        .cloned()
        .collect();
    if st.sort_by_name {
        entries.sort_by(|a, b| {
            (
                a.registration.course.id,
                fold(a.registration.display_name()),
            )
                .cmp(&(
                    b.registration.course.id,
                    fold(b.registration.display_name()),
                ))
        });
    }
    let mut rows: Vec<Row> = Vec::new();
    let mut courses: Vec<Course> = app
        .data
        .seats
        .iter()
        .filter(|s| s.semester == semester && st.slot.is_none_or(|slot| s.course.time_slot == slot))
        .map(|s| s.course.clone())
        .collect();
    courses.sort_by(|a, b| (a.time_slot, &a.quota).cmp(&(b.time_slot, &b.quota)));
    let filtering = !query.is_empty() || st.outcome.is_some();
    for course in courses {
        let group: Vec<&CallEntryDetail> = entries
            .iter()
            .filter(|e| e.registration.course.id == course.id)
            .collect();
        let promotion = if semester == 1 && is_open && !first_closed && !second_closed {
            app.data
                .promotions
                .iter()
                .find(|p| p.course.id == course.id && p.vacancies > 0)
                .cloned()
        } else {
            None
        };
        if group.is_empty() && (filtering || promotion.is_none()) {
            continue;
        }
        let seats = app
            .data
            .seats
            .iter()
            .find(|s| s.course.id == course.id && s.semester == semester);
        rows.push(Row::Course {
            seats: seats.map_or(0, |s| s.seats),
            occupied: seats.map_or(0, |s| s.occupied),
            course,
            promotion,
        });
        rows.extend(group.into_iter().cloned().map(Row::Entry));
    }
    let rows = Rc::new(rows);
    let shown = rows.iter().filter(|r| matches!(r, Row::Entry(_))).count();

    // Cabeçalho.
    let last = app.data.last_call_number();
    let closed_since = app
        .data
        .semesters
        .iter()
        .any(|s| s.closed_after_call.is_some_and(|n| n >= call.number));
    let mut actions = div().flex().gap_2();
    if is_open {
        let title = call.title();
        actions = actions.child(
            Button::new("call-close")
                .label("Fechar chamada")
                .primary()
                .disabled(summary.pending > 0)
                .tooltip(if summary.pending > 0 {
                    "Registre todas as convocações e convites antes de fechar."
                } else {
                    "Fecha a chamada. Dá para reabrir enquanto ela for a última."
                })
                .on_click(cx.listener(move |app, _, window, cx| {
                    let t = title.clone();
                    app.run(window, cx, format!("{t} fechada."), |s| {
                        s.close_call(call_id)
                    });
                })),
        );
    } else if call.number == last {
        let title = call.title();
        actions = actions.child(
            Button::new("call-reopen")
                .label("Reabrir chamada")
                .disabled(closed_since || app.data.open_call().is_some())
                .tooltip(if closed_since {
                    "Um semestre foi fechado depois desta chamada. Reabra o semestre antes."
                } else {
                    "Permite corrigir as situações desta chamada."
                })
                .on_click(cx.listener(move |app, _, window, cx| {
                    let t = title.clone();
                    app.run(window, cx, format!("{t} reaberta."), |s| {
                        s.reopen_call(call_id)
                    });
                })),
        );
    }
    let header = div()
        .flex()
        .items_center()
        .gap_3()
        .child(
            Button::new("call-back")
                .icon(IconName::ArrowLeft)
                .ghost()
                .small()
                .tooltip("Voltar para Chamadas")
                .on_click(cx.listener(|app, _, _, cx| app.go(Page::Calls, cx))),
        )
        .child(ui::title(call.title()))
        .child(if is_open {
            Tag::info().small().child("Aberta")
        } else {
            Tag::secondary().small().child("Fechada")
        })
        .child(ui::muted(
            if summary.pending > 0 {
                ui::plural(summary.pending, "pendente", "pendentes")
            } else {
                "nada pendente".into()
            },
            cx,
        ))
        .child(div().flex_1())
        .child(actions);

    // Abas de semestre.
    let mut tabs = div().flex().gap_1();
    for s in [1i64, 2] {
        let sum = summary
            .semesters
            .iter()
            .find(|x| x.semester == s)
            .cloned()
            .unwrap_or_default();
        let count = app
            .data
            .call_entries
            .iter()
            .filter(|e| e.entry.semester == s)
            .count();
        let mut label = format!("{s}º semestre · {count}");
        if sum.pending > 0 {
            label.push_str(&format!(" ({} pendentes)", sum.pending));
        }
        if app.data.semester(s).is_some_and(|x| x.is_closed()) {
            label.push_str(" · fechado");
        }
        tabs = tabs.child(
            ui::chip(("call-sem", s as usize), label, semester == s).on_click(cx.listener(
                move |app, _, _, cx| {
                    app.call_view.semester = s;
                    app.call_view.selected.clear();
                    if s == 2 && app.call_view.outcome == Some(Outcome::Declined) {
                        app.call_view.outcome = None;
                    }
                    cx.notify();
                },
            )),
        );
    }

    // Filtros.
    let mut top = div().flex().flex_wrap().items_center().gap_1();
    top = top.child(
        div()
            .w(px(280.))
            .mr_3()
            .child(Input::new(&app.call_view.search).small().cleanable(true)),
    );
    top = top.child(ui::muted("Ordem:", cx).mr_1());
    for (i, (label, by_name)) in [("Classificação", false), ("Nome", true)]
        .into_iter()
        .enumerate()
    {
        top = top.child(
            ui::chip(("call-sort", i), label, st.sort_by_name == by_name).on_click(cx.listener(
                move |app, _, _, cx| {
                    app.call_view.sort_by_name = by_name;
                    cx.notify();
                },
            )),
        );
    }
    let mut chips = div().flex().flex_wrap().items_center().gap_1();
    chips = chips.child(ui::muted("Turno:", cx).mr_1());
    for (i, (label, value)) in [
        ("Todos", None),
        ("Matutino", Some(TimeSlot::Morning)),
        ("Noturno", Some(TimeSlot::Evening)),
    ]
    .into_iter()
    .enumerate()
    {
        chips = chips.child(
            ui::chip(("call-slot", i), label, st.slot == value).on_click(cx.listener(
                move |app, _, _, cx| {
                    app.call_view.slot = value;
                    cx.notify();
                },
            )),
        );
    }
    chips = chips.child(ui::muted("Situação:", cx).ml_3().mr_1());
    let mut outcomes = vec![
        ("Todas", None),
        ("Pendentes", Some(Outcome::Pending)),
        ("Matricularam", Some(Outcome::Enrolled)),
        ("Faltaram", Some(Outcome::Absent)),
    ];
    if semester == 1 {
        outcomes.push(("Recusaram subir", Some(Outcome::Declined)));
    }
    for (i, (label, value)) in outcomes.into_iter().enumerate() {
        chips = chips.child(
            ui::chip(("call-outcome", i), label, st.outcome == value).on_click(cx.listener(
                move |app, _, _, cx| {
                    app.call_view.outcome = value;
                    cx.notify();
                },
            )),
        );
    }
    let filters = div().flex().flex_col().gap_2().child(top).child(chips);

    // Ações em lote.
    let selected = st.selected.len();
    let bulk = if is_open && selected > 0 {
        let bulk_button =
            |id: &'static str, label: &'static str, outcome: Outcome, cx: &mut Context<SisuApp>| {
                small_button(id, label).on_click(cx.listener(move |app, _, window, cx| {
                    let items: Vec<(i64, EntryKind)> = app
                        .data
                        .call_entries
                        .iter()
                        .filter(|e| {
                            app.call_view.selected.contains(&e.entry.registration_id)
                                && e.entry.kind != EntryKind::Promotion
                        })
                        .map(|e| (e.entry.registration_id, e.entry.kind))
                        .collect();
                    let n = items.len();
                    if app
                        .run(
                            window,
                            cx,
                            format!(
                                "{} atualizadas.",
                                ui::plural(n as i64, "convocação", "convocações")
                            ),
                            |s| s.set_outcomes(call_id, &items, outcome),
                        )
                        .is_some()
                    {
                        app.call_view.selected.clear();
                    }
                }))
            };
        Some(
            div()
                .flex()
                .items_center()
                .gap_2()
                .px_3()
                .py_2()
                .rounded_md()
                .bg(cx.theme().accent)
                .child(div().text_sm().child(ui::plural(
                    selected as i64,
                    "selecionada",
                    "selecionadas",
                )))
                .child(
                    bulk_button("bulk-enrolled", "Matricularam", Outcome::Enrolled, cx).primary(),
                )
                .child(bulk_button("bulk-absent", "Faltaram", Outcome::Absent, cx).danger())
                .child(
                    bulk_button("bulk-pending", "Voltar para pendente", Outcome::Pending, cx)
                        .ghost(),
                )
                .child(div().flex_1())
                .child(
                    small_button("bulk-clear", "Limpar seleção")
                        .ghost()
                        .on_click(cx.listener(|app, _, _, cx| {
                            app.call_view.selected.clear();
                            cx.notify();
                        })),
                ),
        )
    } else {
        None
    };

    // Seleciona todos os visíveis (pendentes ou não) que não são convites.
    let visible_ids: Vec<i64> = rows
        .iter()
        .filter_map(|r| match r {
            Row::Entry(e) if e.entry.kind != EntryKind::Promotion => Some(e.entry.registration_id),
            _ => None,
        })
        .collect();
    let all_selected =
        !visible_ids.is_empty() && visible_ids.iter().all(|id| st.selected.contains(id));
    let head = ui::table_head(cx)
        .child(
            div()
                .w(px(24.))
                .flex_none()
                .child(if is_open && !visible_ids.is_empty() {
                    Checkbox::new("select-all")
                        .checked(all_selected)
                        .on_click(cx.listener(move |app, checked: &bool, _, cx| {
                            for id in &visible_ids {
                                if *checked {
                                    app.call_view.selected.insert(*id);
                                } else {
                                    app.call_view.selected.remove(id);
                                }
                            }
                            cx.notify();
                        }))
                        .into_any_element()
                } else {
                    div().into_any_element()
                }),
        )
        .child(ui::cell(0.06).child("Class."))
        .child(ui::cell(0.30).child("Nome"))
        .child(ui::cell(0.16).child("Origem"))
        .child(ui::cell(0.16).child("Situação"))
        .child(div().flex_1().child("Registrar"));

    let list = if rows.is_empty() {
        ui::empty(
            if app
                .data
                .call_entries
                .iter()
                .any(|e| e.entry.semester == semester)
            {
                "Ninguém com esses filtros."
            } else {
                "Ninguém foi convocado para este semestre nesta chamada."
            },
            cx,
        )
        .into_any_element()
    } else {
        let rows2 = rows.clone();
        uniform_list(
            "call-roster",
            rows.len(),
            cx.processor(move |app, range: std::ops::Range<usize>, _window, cx| {
                range
                    .map(|ix| render_row(app, call_id, is_open, ix, &rows2[ix], cx))
                    .collect::<Vec<_>>()
            }),
        )
        .flex_1()
        .into_any_element()
    };

    let mut info = None;
    if semester == 1 && is_open && first_closed {
        info = Some(ui::muted(
            "O 1º semestre está fechado: não dá para subir alunos do 2º.",
            cx,
        ));
    } else if is_open && second_closed {
        info = Some(ui::muted(
            "O 2º semestre está fechado: ninguém do 2º é convidado a subir, porque a vaga que ele deixaria lá não seria preenchida. As vagas livres do 1º vão para a lista de espera.",
            cx,
        ));
    } else if semester == 2 && is_open {
        info = Some(ui::muted(
            "Quando sobra vaga no 1º semestre do mesmo curso, a próxima chamada convida quem está matriculado aqui a subir, antes da lista de espera. Durante a chamada, dá para convidar também pelo botão de subir.",
            cx,
        ));
    }

    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .gap_3()
        .p_5()
        .child(header)
        .child(tabs)
        .children(info)
        .child(filters)
        .children(bulk)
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
        .child(ui::muted(
            format!(
                "{} na lista",
                ui::plural(shown as i64, "convocação", "convocações")
            ),
            cx,
        ))
        .into_any_element()
}

fn render_row(
    app: &SisuApp,
    call_id: i64,
    is_open: bool,
    ix: usize,
    row: &Row,
    cx: &mut Context<SisuApp>,
) -> AnyElement {
    match row {
        Row::Course {
            course,
            seats,
            occupied,
            promotion,
        } => {
            let free = (seats - occupied).max(0);
            let mut line = div()
                .w_full()
                .flex()
                .items_center()
                .gap_3()
                .px_3()
                .h(px(ui::ROW_HEIGHT))
                .bg(cx.theme().muted)
                .border_b_1()
                .border_color(cx.theme().border)
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(course.title()),
                )
                .child(
                    ui::muted(
                        format!(
                            "{} · {} · {}",
                            ui::plural(*seats, "vaga", "vagas"),
                            ui::plural(*occupied, "ocupada", "ocupadas"),
                            ui::plural(free, "livre", "livres")
                        ),
                        cx,
                    )
                    .flex_none(),
                );
            if let Some(p) = promotion {
                let options = p.clone();
                let eligible = p.eligible.len();
                line = line.child(div().flex_1()).child(
                    div().flex_none().child(
                        small_button(
                            ("promote", course.id as usize),
                            format!("Subir do 2º semestre ({})", p.vacancies),
                        )
                        .icon(IconName::ArrowUp)
                        .primary()
                        .disabled(eligible == 0)
                        .tooltip(if eligible == 0 {
                            "Nenhum aluno matriculado no 2º semestre deste curso pode subir."
                        } else {
                            "Convida um aluno matriculado no 2º semestre a começar no 1º."
                        })
                        .on_click(cx.listener(
                            move |app, _, window, cx| {
                                open_promotion(app, call_id, options.clone(), window, cx)
                            },
                        )),
                    ),
                );
            }
            line.into_any_element()
        }
        Row::Entry(e) => {
            let reg = &e.registration;
            let rid = reg.id;
            let kind = e.entry.kind;
            let outcome = e.entry.outcome;
            let selectable = is_open && kind != EntryKind::Promotion;
            let checked = app.call_view.selected.contains(&rid);
            let moved_up =
                kind != EntryKind::Promotion && e.entry.semester == 2 && reg.semester() == Some(1);
            let name = div()
                .id(("call-name", ix))
                .flex()
                .items_center()
                .gap_2()
                .cursor_pointer()
                .hover(|s| s.underline())
                .on_click(
                    cx.listener(move |app, _, window, cx| registration::open(app, rid, window, cx)),
                )
                .child(
                    div()
                        .overflow_hidden()
                        .text_ellipsis()
                        .whitespace_nowrap()
                        .child(reg.display_name().to_string()),
                );

            let mut buttons = div().flex().gap_1();
            if is_open {
                let set = |id: (&'static str, usize),
                           label: &'static str,
                           to: Outcome,
                           cx: &mut Context<SisuApp>| {
                    small_button(id, label).on_click(cx.listener(move |app, _, window, cx| {
                        app.run(window, cx, None, |s| s.set_outcome(call_id, rid, kind, to));
                    }))
                };
                match (kind, outcome) {
                    (EntryKind::Promotion, Outcome::Pending) => {
                        buttons = buttons
                            .child(set(("acc", ix), "Aceitou", Outcome::Enrolled, cx).primary())
                            .child(set(("dec", ix), "Recusou", Outcome::Declined, cx).warning());
                    }
                    (_, Outcome::Pending) => {
                        buttons = buttons
                            .child(set(("enr", ix), "Matriculou", Outcome::Enrolled, cx).primary())
                            .child(set(("abs", ix), "Faltou", Outcome::Absent, cx).danger());
                    }
                    _ => {
                        buttons = buttons
                            .child(set(("undo", ix), "Desfazer", Outcome::Pending, cx).ghost());
                    }
                }
                if kind == EntryKind::Promotion {
                    buttons = buttons.child(
                        small_button(("withdraw", ix), "Retirar")
                            .ghost()
                            .tooltip("Retira o convite: a vaga do 1º volta a ficar livre e o aluno é convidado de novo na próxima chamada. Se ele não quer subir, marque Recusou.")
                            .on_click(cx.listener(move |app, _, window, cx| {
                                app.run(window, cx, "Convite retirado.".to_string(), |s| {
                                    s.withdraw_promotion(call_id, rid)
                                });
                            })),
                    );
                }
            }
            if moved_up {
                buttons = buttons.child(ui::muted("subiu para o 1º semestre", cx).text_xs());
            }

            ui::table_row(ix, cx)
                .child(div().w(px(24.)).flex_none().child(if selectable {
                    Checkbox::new(("sel", ix))
                        .checked(checked)
                        .on_click(cx.listener(move |app, checked: &bool, _, cx| {
                            if *checked {
                                app.call_view.selected.insert(rid);
                            } else {
                                app.call_view.selected.remove(&rid);
                            }
                            cx.notify();
                        }))
                        .into_any_element()
                } else {
                    div().into_any_element()
                }))
                .child(ui::cell(0.06).child(if reg.ranking > 0 {
                    reg.ranking.to_string()
                } else {
                    "—".into()
                }))
                .child(ui::cell(0.30).child(name))
                .child(ui::cell(0.16).child(ui::kind_tag(kind)))
                .child(ui::cell(0.16).child(ui::outcome_tag(kind, outcome)))
                .child(div().flex_1().min_w_0().overflow_hidden().child(buttons))
                .into_any_element()
        }
    }
}

/// Diálogo para escolher quem do 2º semestre é convidado a subir.
fn open_promotion(
    app: &mut SisuApp,
    call_id: i64,
    options: PromotionOptions,
    window: &mut Window,
    cx: &mut Context<SisuApp>,
) {
    let _ = app;
    let this = cx.entity().downgrade();
    window.open_dialog(cx, move |dialog, _, cx| {
        let mut list = div().flex().flex_col().gap_1();
        for (i, r) in options.eligible.iter().enumerate() {
            let rid = r.id;
            let this = this.clone();
            let name = r.display_name().to_string();
            list = list.child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .when(i == 0, |d| d.bg(cx.theme().accent))
                    .child(div().w(px(48.)).text_sm().child(if r.ranking > 0 {
                        format!("{}º", r.ranking)
                    } else {
                        "—".to_string()
                    }))
                    .child(div().flex_1().text_sm().child(name.clone()))
                    .when(r.selection_kind == SelectionKind::Waitlist, |d| {
                        d.child(ui::muted("lista de espera", cx).text_xs())
                    })
                    .when(i == 0, |d| d.child(ui::muted("sugerido", cx).text_xs()))
                    .child(
                        Button::new(("invite", i))
                            .label("Convidar")
                            .small()
                            .primary()
                            .on_click(move |_, window, cx| {
                                window.close_dialog(cx);
                                let name = name.clone();
                                let _ = this.update(cx, |app, cx| {
                                    app.run(window, cx, format!("{name} foi convidado(a) a subir."), |s| {
                                        s.offer_promotion(call_id, rid)
                                    });
                                });
                            }),
                    ),
            );
        }
        dialog
            .title(format!("Subir do 2º semestre · {}", options.course.title()))
            .w(px(560.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(div().text_sm().child(format!(
                        "{} no 1º semestre. Convide um aluno matriculado no 2º semestre do mesmo curso, na ordem sugerida \
                         (aprovados primeiro, depois a lista de espera, cada um pela classificação). \
                         Se aceitar, a vaga dele no 2º semestre vai para a lista de espera na próxima chamada; se recusar, \
                         não é convidado de novo.",
                        ui::plural(options.vacancies, "vaga livre", "vagas livres")
                    )))
                    .child(div().id("promotion-list").max_h(px(360.)).overflow_y_scroll().child(list)),
            )
    });
}
