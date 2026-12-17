//! Painel: resumo da seleção, das vagas e da chamada atual.

use gpui_kit::component::{ActiveTheme as _, button::ButtonVariants as _};
use gpui_kit::*;
use sisu_core::{RegistrationStatus, SelectionKind, TimeSlot};

use crate::app::{Page, SisuApp, small_button};
use crate::ui;

pub fn render(app: &mut SisuApp, _window: &mut Window, cx: &mut Context<SisuApp>) -> AnyElement {
    let d = &app.data;
    let mut page = ui::page(cx).child(ui::title("Painel"));

    // Próximo passo sugerido.
    let (next, target): (String, Page) = if d.approved.is_none() {
        (
            "Comece importando a lista de aprovados do SISU.".into(),
            Page::Data,
        )
    } else if let Some(c) = d.open_call() {
        if c.pending > 0 {
            (
                format!(
                    "A {} está aberta com {}. Registre quem se matriculou ou faltou.",
                    c.call.title(),
                    ui::plural(c.pending, "convocação pendente", "convocações pendentes")
                ),
                Page::Call(c.call.id),
            )
        } else {
            (
                format!(
                    "Todas as convocações da {} foram registradas. Você pode fechá-la.",
                    c.call.title()
                ),
                Page::Call(c.call.id),
            )
        }
    } else if d.waitlist.is_none() {
        (
            "Importe a lista de espera para convocar as vagas que sobraram.".into(),
            Page::Data,
        )
    } else if d.semesters.iter().all(|s| s.is_closed()) {
        ("Os dois semestres estão fechados.".into(), Page::Calls)
    } else {
        (
            "Nenhuma chamada aberta. Veja a prévia da próxima chamada em Chamadas.".into(),
            Page::Calls,
        )
    };
    page = page.child(
        ui::card(cx)
            .flex_row()
            .items_center()
            .gap_4()
            .child(div().flex_1().text_sm().child(next))
            .child(
                small_button("dash-next", "Ir")
                    .primary()
                    .on_click(cx.listener(move |app, _, _, cx| app.go(target, cx))),
            ),
    );

    // Seleções.
    let count = |kind: SelectionKind| {
        d.registrations
            .iter()
            .filter(|r| r.selection_kind == kind)
            .count()
    };
    let mut selections = div().flex().gap_4();
    for (kind, label, sel) in [
        (SelectionKind::Approved, "Lista de aprovados", &d.approved),
        (SelectionKind::Waitlist, "Lista de espera", &d.waitlist),
    ] {
        let body = match sel {
            Some(s) => ui::card(cx)
                .flex_1()
                .min_w_0()
                .child(ui::subtitle(label))
                .child(ui::stat("inscrições", count(kind).to_string(), cx))
                .child(
                    ui::muted(format!("{} · {} · {}", s.year, s.institution, s.degree), cx)
                        .truncate(),
                ),
            None => ui::card(cx)
                .flex_1()
                .min_w_0()
                .child(ui::subtitle(label))
                .child(ui::muted("Não importada.", cx)),
        };
        selections = selections.child(body);
    }
    page = page.child(selections);

    // Semestres.
    let mut semesters = div().flex().gap_4();
    for s in &d.semesters {
        let enrolled = d
            .registrations
            .iter()
            .filter(|r| {
                r.status() == RegistrationStatus::Enrolled && r.semester() == Some(s.number)
            })
            .count();
        let state = match s.closed_after_call {
            Some(n) => format!("Fechado após a {n}ª chamada"),
            None => "Aberto".to_string(),
        };
        let mut by_slot = div().flex().gap_6();
        for slot in TimeSlot::ALL {
            let n = d
                .registrations
                .iter()
                .filter(|r| {
                    r.status() == RegistrationStatus::Enrolled
                        && r.semester() == Some(s.number)
                        && r.course.time_slot == slot
                })
                .count();
            by_slot = by_slot.child(ui::stat(
                format!("matriculados · {}", slot.label()),
                n.to_string(),
                cx,
            ));
        }
        semesters = semesters.child(
            ui::card(cx)
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .flex()
                        .justify_between()
                        .child(ui::subtitle(format!("{}º semestre", s.number)))
                        .child(ui::muted(state, cx)),
                )
                .child(ui::meter(s.occupied, s.seats, cx))
                .child(ui::muted(
                    format!(
                        "{} de {} vagas ocupadas · {} matriculados",
                        s.occupied, s.seats, enrolled
                    ),
                    cx,
                ))
                .child(by_slot),
        );
    }
    if !d.semesters.is_empty() && d.approved.is_some() {
        page = page.child(semesters);
    }

    // Chamadas.
    if !d.calls.is_empty() {
        let mut list = ui::card(cx).child(ui::subtitle("Chamadas"));
        for c in d.calls.iter().rev().take(5) {
            let enrolled: i64 = c.semesters.iter().map(|s| s.enrolled).sum();
            let absent: i64 = c.semesters.iter().map(|s| s.absent).sum();
            let id = c.call.id;
            list = list.child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .py_1()
                    .border_t_1()
                    .border_color(cx.theme().border)
                    .child(
                        div()
                            .w(px(120.))
                            .font_weight(FontWeight::MEDIUM)
                            .child(c.call.title()),
                    )
                    .child(div().w(px(80.)).text_sm().child(c.call.status.label()))
                    .child(ui::muted(
                        format!(
                            "{} matriculados · {} faltosos · {} pendentes",
                            enrolled, absent, c.pending
                        ),
                        cx,
                    ))
                    .child(div().flex_1())
                    .child(
                        small_button(SharedString::from(format!("dash-call-{id}")), "Abrir")
                            .ghost()
                            .on_click(cx.listener(move |app, _, _, cx| app.go(Page::Call(id), cx))),
                    ),
            );
        }
        page = page.child(list);
    }

    page.into_any_element()
}
