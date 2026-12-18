//! Chamadas: semestres, linha do tempo das chamadas e prévia da próxima.

use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Sizable as _, WindowExt as _,
    button::{Button, ButtonVariants as _},
    tag::Tag,
};
use gpui_kit::*;
use sisu_core::{CallPlan, CallStatus, CallSummary};

use crate::app::{Page, SisuApp, small_button};
use crate::ui;

pub fn render(app: &mut SisuApp, _window: &mut Window, cx: &mut Context<SisuApp>) -> AnyElement {
    let d = &app.data;
    if d.approved.is_none() {
        return ui::page(cx)
            .child(ui::title("Chamadas"))
            .child(ui::empty(
                "Importe a lista de aprovados em Dados para abrir a 1ª chamada.",
                cx,
            ))
            .into_any_element();
    }
    let open = d.open_call().map(|c| c.call.clone());
    let last = d.last_call_number();

    let (new_disabled, new_reason) = if let Some(c) = &open {
        (true, format!("Feche a {} antes de criar outra.", c.title()))
    } else if d.semesters.iter().all(|s| s.is_closed()) {
        (true, "Os dois semestres estão fechados.".to_string())
    } else {
        (
            false,
            "Mostra quem seria convocado antes de criar a chamada.".to_string(),
        )
    };

    let header = div()
        .flex()
        .items_center()
        .gap_3()
        .child(ui::title("Chamadas"))
        .child(div().flex_1())
        .child(
            Button::new("new-call")
                .label("Nova chamada")
                .primary()
                .disabled(new_disabled)
                .tooltip(new_reason)
                .on_click(cx.listener(|app, _, window, cx| open_preview(app, window, cx))),
        );

    // Semestres.
    let mut semesters = div().flex().gap_4();
    for s in d.semesters.clone() {
        let number = s.number;
        let (button, reason) = match s.closed_after_call {
            Some(after) => {
                let blocked = last > after;
                let reason = if blocked {
                    "Há chamadas criadas depois do fechamento. Exclua-as antes de reabrir."
                        .to_string()
                } else {
                    "Volta a receber convocações da lista de espera.".to_string()
                };
                (
                    Button::new(("reopen-sem", number as usize))
                        .label("Reabrir")
                        .small()
                        .disabled(blocked)
                        .on_click(cx.listener(move |app, _, window, cx| {
                            app.run(window, cx, format!("{number}º semestre reaberto."), |s| {
                                s.reopen_semester(number)
                            });
                        })),
                    reason,
                )
            }
            None => {
                let reason = if open.is_some() {
                    "Feche a chamada aberta antes de fechar o semestre.".to_string()
                } else if number == 1 {
                    "Fechar o 1º semestre manda a lista de espera só para o 2º, e ninguém mais sobe do 2º para o 1º.".to_string()
                } else {
                    "As próximas chamadas não convocam mais para este semestre.".to_string()
                };
                (
                    Button::new(("close-sem", number as usize))
                        .label("Fechar")
                        .small()
                        .disabled(open.is_some() || d.calls.is_empty())
                        .on_click(cx.listener(move |app, _, window, cx| {
                            app.confirm(
                                window,
                                cx,
                                format!("Fechar o {number}º semestre?"),
                                format!(
                                    "As próximas chamadas não vão convocar ninguém para o {number}º semestre{}. Dá para reabrir enquanto não houver chamada nova.",
                                    if number == 1 { " e não será possível subir alunos do 2º" } else { "" }
                                ),
                                "Fechar semestre",
                                false,
                                move |app, window, cx| {
                                    app.run(window, cx, format!("{number}º semestre fechado."), |s| s.close_semester(number));
                                },
                            )
                        })),
                    reason,
                )
            }
        };
        let tag = match s.closed_after_call {
            Some(n) => Tag::secondary()
                .small()
                .child(format!("Fechado após a {n}ª chamada")),
            None => Tag::success().small().child("Aberto"),
        };
        semesters = semesters.child(
            ui::card(cx)
                .flex_1()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(ui::subtitle(format!("{}º semestre", s.number)))
                        .child(tag)
                        .child(div().flex_1())
                        .child(button.tooltip(reason)),
                )
                .child(ui::meter(s.occupied, s.seats, cx))
                .child(ui::muted(
                    format!(
                        "{} de {} vagas ocupadas · {} livres",
                        s.occupied,
                        s.seats,
                        s.vacancies()
                    ),
                    cx,
                )),
        );
    }

    // Linha do tempo.
    let mut timeline = div().flex().flex_col().gap_3();
    for c in d.calls.iter().rev() {
        timeline = timeline.child(call_card(app, c, last, cx));
    }

    ui::page(cx)
        .child(header)
        .child(semesters)
        .child(ui::subtitle("Linha do tempo"))
        .child(timeline)
        .into_any_element()
}

fn call_card(app: &SisuApp, c: &CallSummary, last: i64, cx: &mut Context<SisuApp>) -> Div {
    let id = c.call.id;
    let number = c.call.number;
    let title = c.call.title();
    let is_open = c.call.status == CallStatus::Calling;
    let is_last = number == last;
    let closed_since = app
        .data
        .semesters
        .iter()
        .any(|s| s.closed_after_call.is_some_and(|n| n >= number));

    let status = if is_open {
        Tag::info().small().child("Aberta")
    } else {
        Tag::secondary().small().child("Fechada")
    };
    let mut actions = div().flex().gap_1();
    actions = actions.child(
        small_button(
            ("manage", id as usize),
            if is_open { "Gerenciar" } else { "Ver" },
        )
        .primary()
        .on_click(cx.listener(move |app, _, _, cx| app.go(Page::Call(id), cx))),
    );
    if is_open {
        let t = title.clone();
        actions = actions.child(
            small_button(("close-call", id as usize), "Fechar")
                .disabled(c.pending > 0)
                .tooltip(if c.pending > 0 {
                    "Registre todas as convocações antes de fechar."
                } else {
                    "Fecha a chamada."
                })
                .on_click(cx.listener(move |app, _, window, cx| {
                    let t2 = t.clone();
                    app.run(window, cx, format!("{t2} fechada."), |s| s.close_call(id));
                })),
        );
        if number > 1 && is_last && !closed_since {
            let t = title.clone();
            actions = actions.child(small_button(("delete-call", id as usize), "Excluir").danger().ghost().on_click(cx.listener(
                move |app, _, window, cx| {
                    let t = t.clone();
                    app.confirm(
                        window,
                        cx,
                        format!("Excluir a {t}?"),
                        "Todas as convocações e adiantamentos desta chamada serão desfeitos, e os candidatos voltam para a lista de espera.",
                        "Excluir chamada",
                        true,
                        move |app, window, cx| {
                            app.run(window, cx, format!("{t} excluída."), |s| s.delete_call(id));
                        },
                    )
                },
            )));
        }
    } else if is_last {
        let t = title.clone();
        actions = actions.child(
            small_button(("reopen-call", id as usize), "Reabrir")
                .disabled(closed_since || app.data.open_call().is_some())
                .tooltip(if closed_since {
                    "Um semestre foi fechado depois desta chamada. Reabra o semestre antes."
                } else {
                    "Permite corrigir as situações desta chamada."
                })
                .on_click(cx.listener(move |app, _, window, cx| {
                    let t = t.clone();
                    app.run(window, cx, format!("{t} reaberta."), |s| s.reopen_call(id));
                })),
        );
    }

    let mut summary = div().flex().flex_col().gap_1();
    for s in c
        .semesters
        .iter()
        .filter(|s| s.initial + s.waitlist + s.promotion > 0)
    {
        let mut parts = vec![
            format!("{} convocados", s.initial + s.waitlist),
            format!("{} matriculados", s.enrolled),
            format!("{} faltosos", s.absent),
        ];
        if s.pending > 0 {
            parts.push(format!("{} pendentes", s.pending));
        }
        if s.semester == 1 && s.promotion > 0 {
            parts.push(format!(
                "{} subiram de {} convidados",
                s.promotion_accepted, s.promotion
            ));
        }
        summary = summary.child(
            div()
                .flex()
                .flex_col()
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::MEDIUM)
                        .child(format!("{}º semestre", s.semester)),
                )
                .child(ui::muted(parts.join(" · "), cx)),
        );
    }
    let origin = if number == 1 {
        "Lista de aprovados"
    } else {
        "Lista de espera"
    };

    ui::card(cx)
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .text_base()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(title),
                )
                .child(status)
                .child(ui::muted(origin, cx))
                .child(div().flex_1())
                .child(actions),
        )
        .child(summary)
}

/// Abre a prévia da próxima chamada.
pub fn open_preview(app: &mut SisuApp, window: &mut Window, cx: &mut Context<SisuApp>) {
    let Some(store) = app.store() else { return };
    let plan = match store.preview_call() {
        Ok(p) => p,
        Err(err) => {
            app.notify_err(err.to_string(), window, cx);
            return;
        }
    };
    let this = cx.entity().downgrade();
    window.open_dialog(cx, move |dialog, _, cx| {
        let total = plan.total();
        let this = this.clone();
        let footer = div()
            .flex()
            .justify_end()
            .gap_2()
            .child(
                Button::new("preview-cancel")
                    .label("Cancelar")
                    .on_click(|_, window, cx| window.close_dialog(cx)),
            )
            .child(
                Button::new("preview-create")
                    .label(format!("Criar chamada ({total})"))
                    .primary()
                    .disabled(total == 0)
                    .on_click(move |_, window, cx| {
                        window.close_dialog(cx);
                        let _ = this.update(cx, |app, cx| {
                            if let Some(call) = app.run(window, cx, None, |s| s.create_call()) {
                                app.notify_ok(format!("{} criada.", call.title()), window, cx);
                                app.go(Page::Call(call.id), cx);
                            }
                        });
                    }),
            );
        dialog
            .title(format!("Prévia da {}ª chamada", plan.number))
            .w(px(720.))
            .child(preview_body(&plan, cx))
            .footer(footer)
    });
}

fn preview_body(plan: &CallPlan, cx: &App) -> Div {
    let mut body = div().flex().flex_col().gap_3();
    let promotions = plan.promotions();
    let w1 = plan.waitlist(1);
    let w2 = plan.waitlist(2);
    body = body.child(
        div()
            .flex()
            .gap_6()
            .child(ui::stat("convites para subir", promotions.to_string(), cx))
            .child(ui::stat("da espera no 1º", w1.to_string(), cx))
            .child(ui::stat("da espera no 2º", w2.to_string(), cx)),
    );
    for s in &plan.semesters {
        if let Some(n) = s.closed_after_call {
            body = body.child(ui::muted(
                format!(
                    "O {}º semestre está fechado (desde a {n}ª chamada) e não recebe convocações.",
                    s.number
                ),
                cx,
            ));
        }
    }
    if promotions > 0 {
        body = body.child(ui::muted(
            "As vagas livres do 1º semestre vão primeiro para quem está matriculado no 2º. \
             O convite reserva a vaga até o aluno responder; quem recusa não é convidado de novo, \
             e a vaga volta para a próxima chamada.",
            cx,
        ));
    }
    if plan.total() == 0 {
        body = body.child(ui::note(
            "Ninguém seria convocado: não há vagas abertas com alunos do 2º para subir nem candidatos na lista de espera.",
            cx,
        ));
    }
    let mut table = div()
        .flex()
        .flex_col()
        .rounded_md()
        .border_1()
        .border_color(cx.theme().border)
        .overflow_hidden();
    table = table.child(
        ui::table_head(cx)
            .child(ui::cell(0.12).child("Turno"))
            .child(ui::cell(0.30).child("Modalidade"))
            .child(ui::cell(0.14).child("Vagas 1º/2º"))
            .child(div().flex_1().child("Convocados")),
    );
    for (ix, c) in plan
        .courses
        .iter()
        .enumerate()
        .filter(|(_, c)| c.vacancies.iter().any(|v| *v > 0))
    {
        let mut names = Vec::new();
        for r in &c.promotions {
            names.push(format!("1º: {} (sobe do 2º)", r.display_name()));
        }
        for (sem, list) in [(1, &c.waitlist1), (2, &c.waitlist2)] {
            for r in list.iter() {
                let rank = if r.ranking > 0 {
                    format!("{}º da espera", r.ranking)
                } else {
                    "espera, sem classificação".to_string()
                };
                names.push(format!("{}º: {} ({rank})", sem, r.display_name()));
            }
        }
        if names.is_empty() {
            names.push("ninguém para convocar".to_string());
        }
        table = table.child(
            div()
                .w_full()
                .flex()
                .items_start()
                .px_3()
                .py_2()
                .text_sm()
                .border_b_1()
                .border_color(cx.theme().table_row_border)
                .bg(if ix % 2 == 1 {
                    cx.theme().table_even
                } else {
                    cx.theme().table
                })
                .child(ui::cell(0.12).child(c.course.time_slot.label()))
                .child(ui::cell(0.30).child(c.course.quota.clone()))
                .child(ui::cell(0.14).child(format!("{} / {}", c.vacancies[0], c.vacancies[1])))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .text_xs()
                        .children(names.into_iter().map(|n| div().truncate().child(n))),
                ),
        );
    }
    body.child(
        div()
            .id("preview-table")
            .max_h(px(360.))
            .overflow_y_scroll()
            .child(table),
    )
}
