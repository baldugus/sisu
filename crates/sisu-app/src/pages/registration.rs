//! Diálogo com os dados de uma inscrição e o histórico de convocações.

use gpui_kit::component::{
    ActiveTheme as _, IconName, Sizable as _, WindowExt as _,
    button::{Button, ButtonVariants as _},
};
use gpui_kit::*;
use sisu_core::RegistrationDetail;

use crate::app::SisuApp;
use crate::ui;

pub fn open(app: &SisuApp, registration_id: i64, window: &mut Window, cx: &mut Context<SisuApp>) {
    let Some(store) = app.store() else { return };
    let detail = match store.registration(registration_id) {
        Ok(d) => d,
        Err(err) => {
            app.notify_err(err.to_string(), window, cx);
            return;
        }
    };
    window.open_dialog(cx, move |dialog, _, cx| {
        let r = &detail.registration;
        dialog
            .title(r.display_name().to_string())
            .w(px(640.))
            .child(body(&detail, cx))
    });
}

fn field(label: &str, value: impl Into<SharedString>, cx: &App) -> Div {
    let value: SharedString = value.into();
    div()
        .flex()
        .flex_col()
        .min_w(px(180.))
        .flex_1()
        .child(
            div()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(label.to_string()),
        )
        .child(div().text_sm().child(if value.is_empty() {
            "—".into()
        } else {
            value
        }))
}

fn body(detail: &RegistrationDetail, cx: &App) -> Div {
    let r = &detail.registration;
    let c = &r.candidate;
    let mut address = vec![c.address_line.clone()];
    if !c.house_number.is_empty() {
        address.push(c.house_number.clone());
    }
    if !c.address_line2.is_empty() {
        address.push(c.address_line2.clone());
    }
    let address = format!(
        "{} — {}, {}/{} — CEP {}",
        address.join(", "),
        c.neighborhood,
        c.municipality,
        c.state,
        c.cep
    );
    let email = c.email.clone();
    let mut history = div().flex().flex_col().gap_1();
    if detail.history.is_empty() {
        history = history.child(ui::muted("Ainda não foi convocado(a).", cx));
    }
    for e in &detail.history {
        history = history.child(
            div()
                .flex()
                .items_center()
                .gap_3()
                .text_sm()
                .child(
                    div()
                        .w(px(110.))
                        .child(format!("{}ª chamada", e.call_number)),
                )
                .child(div().w(px(90.)).child(format!("{}º semestre", e.semester)))
                .child(ui::kind_tag(e.kind))
                .child(ui::outcome_tag(e.kind, e.outcome)),
        );
    }
    let semester = r
        .semester()
        .map(|s| format!("{s}º semestre"))
        .unwrap_or_default();
    div()
        .flex()
        .flex_col()
        .gap_3()
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(ui::status_tag(r.status()))
                .child(ui::muted(semester, cx))
                .child(ui::muted(r.selection_kind.label(), cx)),
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap_3()
                .child(field("Nome civil", c.name.clone(), cx))
                .child(field("Nome social", c.social_name.clone(), cx))
                .child(field("CPF", format_cpf(&c.cpf), cx))
                .child(field("Inscrição do ENEM", r.enrollment_id.clone(), cx))
                .child(field("Nascimento", format_date(&c.birthdate), cx))
                .child(field("Sexo", c.sex.clone(), cx))
                .child(field("Mãe", c.mother_name.clone(), cx))
                .child(field(
                    "Telefones",
                    [c.phone1.as_str(), c.phone2.as_str()]
                        .iter()
                        .filter(|s| !s.is_empty())
                        .cloned()
                        .collect::<Vec<_>>()
                        .join(" · "),
                    cx,
                )),
        )
        .child(
            div()
                .flex()
                .items_end()
                .gap_2()
                .child(field("E-mail", email.clone(), cx))
                .child(
                    Button::new("copy-email")
                        .icon(IconName::Copy)
                        .label("Copiar e-mail")
                        .small()
                        .ghost()
                        .on_click(move |_, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(email.clone()))
                        }),
                ),
        )
        .child(field("Endereço", address, cx))
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap_3()
                .child(field("Turno", r.course.time_slot.label(), cx))
                .child(field("Modalidade", r.course.quota.clone(), cx))
                .child(field(
                    "Classificação",
                    if r.ranking > 0 {
                        r.ranking.to_string()
                    } else {
                        "—".into()
                    },
                    cx,
                ))
                .child(field("Nota final", r.composite_score.to_string(), cx)),
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap_3()
                .child(field("Linguagens", r.languages_score.to_string(), cx))
                .child(field("Humanas", r.humanities_score.to_string(), cx))
                .child(field("Natureza", r.natural_sciences_score.to_string(), cx))
                .child(field("Matemática", r.mathematics_score.to_string(), cx))
                .child(field("Redação", r.essay_score.to_string(), cx)),
        )
        .child(ui::subtitle("Histórico de convocações"))
        .child(history)
}

/// `12345678901` → `123.456.789-01`; outros formatos ficam como vieram.
fn format_cpf(cpf: &str) -> String {
    if cpf.len() == 11 && cpf.bytes().all(|b| b.is_ascii_digit()) {
        format!(
            "{}.{}.{}-{}",
            &cpf[0..3],
            &cpf[3..6],
            &cpf[6..9],
            &cpf[9..11]
        )
    } else {
        cpf.to_string()
    }
}

/// `2005-04-03 00:00:00` → `03/04/2005`; outros formatos ficam como vieram.
fn format_date(date: &str) -> String {
    let d = date.get(..10).unwrap_or(date);
    let parts: Vec<&str> = d.split('-').collect();
    if parts.len() == 3
        && parts[0].len() == 4
        && parts.iter().all(|p| p.bytes().all(|b| b.is_ascii_digit()))
    {
        format!("{}/{}/{}", parts[2], parts[1], parts[0])
    } else {
        date.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::{format_cpf, format_date};

    #[test]
    fn formats() {
        assert_eq!(format_cpf("12345678901"), "123.456.789-01");
        assert_eq!(format_cpf("123"), "123");
        assert_eq!(format_date("2005-04-03 00:00:00"), "03/04/2005");
        assert_eq!(format_date("03/04/2005"), "03/04/2005");
        assert_eq!(format_date(""), "");
    }
}
