//! Dados: importação das listas, exclusões, backup, restauração e limpeza.

use std::path::PathBuf;

use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Sizable as _,
    button::{Button, ButtonVariants as _},
    input::{Input, InputState},
};
use gpui_kit::*;
use sisu_core::{SelectionKind, Sisu};

use crate::app::{SisuApp, legacy_db_present};
use crate::ui;

pub struct State {
    pub year: Entity<InputState>,
    pub last_dir: Option<PathBuf>,
}

impl State {
    pub fn new(window: &mut Window, cx: &mut Context<SisuApp>) -> Self {
        let year = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Ano")
                .default_value(current_year().to_string())
        });
        State {
            year,
            last_dir: None,
        }
    }
}

/// Ano corrente (UTC), sem depender de biblioteca de datas.
pub fn current_year() -> i32 {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    civil_year(secs.div_euclid(86_400))
}

/// Ano do calendário para um número de dias desde 1970-01-01 (algoritmo de
/// Howard Hinnant).
fn civil_year(days: i64) -> i32 {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(month <= 2)) as i32
}

fn parse_year(text: &str) -> Option<i32> {
    let y: i32 = text.trim().parse().ok()?;
    (2000..=2100).contains(&y).then_some(y)
}

fn import(app: &mut SisuApp, kind: SelectionKind, window: &mut Window, cx: &mut Context<SisuApp>) {
    let year = match kind {
        SelectionKind::Approved => match parse_year(&app.data_page.year.read(cx).value()) {
            Some(y) => y,
            None => {
                app.notify_err("Informe o ano da seleção (por exemplo, 2026).", window, cx);
                return;
            }
        },
        SelectionKind::Waitlist => app
            .data
            .approved
            .as_ref()
            .map(|s| s.year)
            .unwrap_or_else(current_year),
    };
    let prompt = match kind {
        SelectionKind::Approved => "Importar lista de aprovados",
        SelectionKind::Waitlist => "Importar lista de espera",
    };
    app.pick_file(window, cx, prompt, move |app, path, window, cx| {
        app.data_page.last_dir = path.parent().map(|p| p.to_path_buf());
        let message = match kind {
            SelectionKind::Approved => {
                "Lista de aprovados importada. A 1ª chamada foi aberta com todos os aprovados."
            }
            SelectionKind::Waitlist => "Lista de espera importada.",
        };
        tracing::info!(path = %path.display(), ?kind, year, "importando seleção");
        app.run(window, cx, message.to_string(), |s| {
            s.load_selection(kind, year, &path)
        });
    });
}

pub fn render(app: &mut SisuApp, _window: &mut Window, cx: &mut Context<SisuApp>) -> AnyElement {
    let d = &app.data;
    let has_approved = d.approved.is_some();
    let has_waitlist = d.waitlist.is_some();

    let import_card = ui::card(cx)
        .child(ui::subtitle("Importar"))
        .child(ui::muted(
            "Use os CSVs exportados do SISU, um arquivo por lista. A lista de aprovados abre a 1ª chamada; quem tem \
             classificação até a metade das vagas do curso vai para o 1º semestre e o restante para o 2º.",
            cx,
        ))
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(div().w(px(90.)).child(Input::new(&app.data_page.year).small().disabled(has_approved)))
                .child(
                    Button::new("import-approved")
                        .label("Importar lista de aprovados")
                        .primary()
                        .disabled(has_approved)
                        .tooltip(if has_approved {
                            "A lista de aprovados já foi importada."
                        } else {
                            "Escolha o CSV da chamada regular."
                        })
                        .on_click(cx.listener(|app, _, window, cx| import(app, SelectionKind::Approved, window, cx))),
                )
                .child(
                    Button::new("import-waitlist")
                        .label("Importar lista de espera")
                        .disabled(!has_approved || has_waitlist)
                        .tooltip(if !has_approved {
                            "Importe a lista de aprovados antes."
                        } else if has_waitlist {
                            "A lista de espera já foi importada."
                        } else {
                            "Escolha o CSV da lista de espera."
                        })
                        .on_click(cx.listener(|app, _, window, cx| import(app, SelectionKind::Waitlist, window, cx))),
                ),
        );

    let mut selections = ui::card(cx).child(ui::subtitle("Seleções importadas"));
    for (kind, label, sel) in [
        (SelectionKind::Approved, "Lista de aprovados", &d.approved),
        (SelectionKind::Waitlist, "Lista de espera", &d.waitlist),
    ] {
        let Some(sel) = sel else {
            selections = selections.child(ui::muted(format!("{label}: não importada."), cx));
            continue;
        };
        let n = d
            .registrations
            .iter()
            .filter(|r| r.selection_kind == kind)
            .count();
        let (title, text) = match kind {
            SelectionKind::Approved => (
                "Excluir a lista de aprovados?",
                "Todas as inscrições, a 1ª chamada e os cursos serão apagados. Só é possível enquanto a 1ª chamada estiver \
                 aberta, sem matrículas, faltas ou adiantamentos registrados, e sem lista de espera.",
            ),
            SelectionKind::Waitlist => (
                "Excluir a lista de espera?",
                "As inscrições da lista de espera serão apagadas. Só é possível enquanto ninguém dela tiver sido convocado.",
            ),
        };
        selections = selections.child(
            div()
                .flex()
                .items_center()
                .gap_3()
                .py_1()
                .border_t_1()
                .border_color(cx.theme().border)
                .child(
                    div()
                        .w(px(150.))
                        .flex_none()
                        .text_sm()
                        .font_weight(FontWeight::MEDIUM)
                        .child(label),
                )
                .child(
                    div().flex_1().min_w_0().child(
                        ui::muted(
                            format!(
                                "{} · {} · {} · {}",
                                ui::plural(n as i64, "inscrição", "inscrições"),
                                sel.year,
                                sel.institution,
                                sel.degree
                            ),
                            cx,
                        )
                        .truncate(),
                    ),
                )
                .child(
                    div().flex_none().child(
                        Button::new(SharedString::from(format!("delete-{label}")))
                            .label("Excluir")
                            .small()
                            .danger()
                            .ghost()
                            .on_click(cx.listener(move |app, _, window, cx| {
                                app.confirm(
                                    window,
                                    cx,
                                    title,
                                    text,
                                    "Excluir",
                                    true,
                                    move |app, window, cx| {
                                        app.run(window, cx, format!("{label} excluída."), |s| {
                                            s.delete_selection(kind)
                                        });
                                    },
                                )
                            })),
                    ),
                ),
        );
    }

    let backup = ui::card(cx)
        .child(ui::subtitle("Backup"))
        .child(ui::muted(
            "O backup é uma cópia completa do banco. Restaurar substitui tudo o que está no SISU pelo conteúdo do backup.",
            cx,
        ))
        .child(
            div()
                .flex()
                .gap_2()
                .child(Button::new("backup").label("Fazer backup").on_click(cx.listener(|app, _, window, cx| {
                    let name = format!("sisu-backup-{}.db", today());
                    app.save_file(window, cx, &name, |app, path, window, cx| {
                        app.run(window, cx, format!("Backup salvo em {}.", path.display()), |s| s.backup(&path));
                    });
                })))
                .child(Button::new("restore").label("Restaurar backup").on_click(cx.listener(|app, _, window, cx| {
                    app.pick_file(window, cx, "Restaurar backup", |app, path, window, cx| {
                        let shown = path.display().to_string();
                        app.confirm(
                            window,
                            cx,
                            "Restaurar este backup?",
                            format!("Tudo o que está no SISU agora será substituído pelo conteúdo de {shown}."),
                            "Restaurar",
                            true,
                            move |app, window, cx| {
                                let path = path.clone();
                                app.run(window, cx, "Backup restaurado.".to_string(), |s| s.restore(&path));
                            },
                        );
                    });
                }))),
        );

    let destroy = ui::card(cx)
        .border_color(cx.theme().danger.opacity(0.5))
        .child(ui::subtitle("Apagar tudo"))
        .child(ui::muted("Apaga o banco inteiro: seleções, chamadas e todas as alterações.", cx))
        .child(div().flex().child(
            Button::new("destroy")
                .label("Apagar Tudo")
                .danger()
                .on_click(cx.listener(|app, _, window, cx| {
                    app.confirm(
                        window,
                        cx,
                        "Apagar tudo?",
                        "Essa ação apagará todas as informações contidas aqui e todas as alterações realizadas, antes de \
                         confirmar garanta que um backup foi realizado. Deseja continuar?",
                        "Apagar Tudo",
                        true,
                        destroy_all,
                    )
                })),
        ));

    let mut info = ui::card(cx)
        .child(ui::subtitle("Arquivo do banco"))
        .child(ui::muted(app.db_path.display().to_string(), cx));
    if let Some(legacy) = legacy_db_present().filter(|p| *p != app.db_path) {
        info = info.child(ui::note(
            format!(
                "Existe um banco do app anterior em {}. Esta versão não o abre nem o altera; para usar os mesmos dados, \
                 importe os CSVs novamente.",
                legacy.display()
            ),
            cx,
        ));
    }

    ui::page(cx)
        .child(ui::title("Dados"))
        .child(import_card)
        .child(selections)
        .child(backup)
        .child(destroy)
        .child(info)
        .into_any_element()
}

fn destroy_all(app: &mut SisuApp, window: &mut Window, cx: &mut Context<SisuApp>) {
    let Some(store) = app.store.take() else {
        return;
    };
    let result = store.destroy().and_then(|()| Sisu::open(&app.db_path));
    match result {
        Ok(s) => {
            app.store = Some(s);
            app.reload();
            app.notify_ok("Todos os dados foram apagados.", window, cx);
        }
        Err(err) => {
            tracing::error!(%err, "erro ao apagar o banco");
            app.open_error = Some(err.to_string());
            app.reload();
            app.notify_err(err.to_string(), window, cx);
        }
    }
    cx.notify();
}

/// Data de hoje (UTC) como AAAA-MM-DD.
fn today() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let days = secs.div_euclid(86_400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}

#[cfg(test)]
mod tests {
    use super::{civil_year, parse_year};

    #[test]
    fn civil_year_matches_known_dates() {
        assert_eq!(civil_year(0), 1970);
        assert_eq!(civil_year(20_819), 2027); // 2027-01-01
        assert_eq!(civil_year(20_818), 2026); // 2026-12-31
        assert_eq!(parse_year(" 2026 "), Some(2026));
        assert_eq!(parse_year("26"), None);
    }
}
