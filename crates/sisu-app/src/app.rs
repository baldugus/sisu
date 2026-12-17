//! A janela principal: navegação, estado carregado do banco e ações comuns
//! (avisos, confirmações, seletores de arquivo).

use std::path::{Path, PathBuf};
use std::rc::Rc;

use gpui_kit::component::{
    ActiveTheme as _, Icon, IconName, Sizable as _, WindowExt as _,
    button::{Button, ButtonVariant},
    notification::Notification,
};
use gpui_kit::*;
use sisu_core::{
    CallEntryDetail, CallSummary, CourseSeats, PromotionOptions, Registration, Selection,
    SelectionKind, SemesterInfo, Sisu,
};

use crate::{cli, pages, ui};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Dashboard,
    Candidates,
    Calls,
    Call(i64),
    Reports,
    Data,
}

impl Page {
    fn nav(self) -> Page {
        match self {
            Page::Call(_) => Page::Calls,
            p => p,
        }
    }
}

const NAV: [(Page, &str, IconName); 5] = [
    (Page::Dashboard, "Painel", IconName::LayoutDashboard),
    (Page::Candidates, "Candidatos", IconName::User),
    (Page::Calls, "Chamadas", IconName::Bell),
    (Page::Reports, "Relatórios", IconName::File),
    (Page::Data, "Dados", IconName::Inbox),
];

/// O que as páginas mostram, lido do banco a cada alteração.
#[derive(Default)]
pub struct Snapshot {
    pub approved: Option<Selection>,
    pub waitlist: Option<Selection>,
    pub calls: Vec<CallSummary>,
    pub semesters: Vec<SemesterInfo>,
    pub seats: Vec<CourseSeats>,
    pub registrations: Vec<Registration>,
    /// Entradas da chamada aberta na página Chamada.
    pub call_entries: Vec<CallEntryDetail>,
    pub promotions: Vec<PromotionOptions>,
}

impl Snapshot {
    pub fn open_call(&self) -> Option<&CallSummary> {
        self.calls
            .iter()
            .find(|c| c.call.status == sisu_core::CallStatus::Calling)
    }

    pub fn call(&self, id: i64) -> Option<&CallSummary> {
        self.calls.iter().find(|c| c.call.id == id)
    }

    pub fn semester(&self, number: i64) -> Option<&SemesterInfo> {
        self.semesters.iter().find(|s| s.number == number)
    }

    pub fn last_call_number(&self) -> i64 {
        self.calls.iter().map(|c| c.call.number).max().unwrap_or(0)
    }
}

pub struct SisuApp {
    pub store: Option<Sisu>,
    pub db_path: PathBuf,
    pub open_error: Option<String>,
    pub legacy_db: bool,
    pub page: Page,
    pub data: Snapshot,
    pub candidates: pages::candidates::State,
    pub call_view: pages::call::State,
    pub reports: pages::reports::State,
    pub data_page: pages::data::State,
}

impl SisuApp {
    pub fn new(db_path: PathBuf, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let (store, open_error, legacy_db) = match Sisu::open(&db_path) {
            Ok(s) => (Some(s), None, false),
            Err(err) => {
                tracing::error!(%err, path = %db_path.display(), "não foi possível abrir o banco");
                let legacy = matches!(err, sisu_core::Error::LegacyDatabase(_));
                (None, Some(err.to_string()), legacy)
            }
        };
        let mut app = SisuApp {
            store,
            db_path,
            open_error,
            legacy_db,
            page: Page::Dashboard,
            data: Snapshot::default(),
            candidates: pages::candidates::State::new(window, cx),
            call_view: pages::call::State::new(window, cx),
            reports: pages::reports::State::default(),
            data_page: pages::data::State::new(window, cx),
        };
        app.reload();
        app
    }

    pub fn store(&self) -> Option<&Sisu> {
        self.store.as_ref()
    }

    /// Relê do banco o que as páginas mostram. Erros de leitura viram log e
    /// deixam a lista vazia; a próxima ação mostra o erro.
    pub fn reload(&mut self) {
        let Some(s) = self.store.as_ref() else {
            self.data = Snapshot::default();
            return;
        };
        fn or_log<T: Default>(what: &str, r: sisu_core::Result<T>) -> T {
            r.unwrap_or_else(|err| {
                tracing::error!(%err, "erro ao ler {what}");
                T::default()
            })
        }
        let mut data = Snapshot {
            approved: or_log("seleção", s.selection(SelectionKind::Approved)),
            waitlist: or_log("seleção", s.selection(SelectionKind::Waitlist)),
            calls: or_log("chamadas", s.calls()),
            semesters: or_log("semestres", s.semesters()),
            seats: or_log("vagas", s.course_seats()),
            registrations: or_log("inscrições", s.registrations()),
            ..Snapshot::default()
        };
        if let Page::Call(id) = self.page {
            if data.calls.iter().any(|c| c.call.id == id) {
                data.call_entries = or_log("entradas", s.call_entries(id));
                data.promotions = or_log("adiantamentos", s.promotion_options(id));
            } else {
                self.page = Page::Calls;
            }
        }
        self.data = data;
        self.call_view.retain_selection(&self.data.call_entries);
        self.reports.fix(&self.data);
    }

    pub fn go(&mut self, page: Page, cx: &mut Context<Self>) {
        if self.page != page
            && let Page::Call(_) = page
        {
            self.call_view.reset();
        }
        self.page = page;
        self.reload();
        cx.notify();
    }

    pub fn notify_ok(&self, message: impl Into<SharedString>, window: &mut Window, cx: &mut App) {
        window.push_notification(Notification::success(message.into()), cx);
    }

    pub fn notify_err(&self, message: impl Into<SharedString>, window: &mut Window, cx: &mut App) {
        window.push_notification(Notification::error(message.into()).autohide(false), cx);
    }

    /// Roda uma alteração no banco, relê tudo e avisa o resultado.
    pub fn run<T>(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        success: impl Into<Option<String>>,
        f: impl FnOnce(&mut Sisu) -> sisu_core::Result<T>,
    ) -> Option<T> {
        let Some(store) = self.store.as_mut() else {
            self.notify_err("O banco de dados não está aberto.", window, cx);
            return None;
        };
        let result = f(store);
        self.reload();
        cx.notify();
        match result {
            Ok(v) => {
                if let Some(msg) = success.into() {
                    self.notify_ok(msg, window, cx);
                }
                Some(v)
            }
            Err(err) => {
                tracing::warn!(%err, "ação recusada");
                self.notify_err(err.to_string(), window, cx);
                None
            }
        }
    }

    /// Pede confirmação antes de uma ação.
    #[allow(clippy::too_many_arguments)]
    pub fn confirm(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
        title: impl Into<SharedString>,
        description: impl Into<SharedString>,
        ok_text: impl Into<SharedString>,
        danger: bool,
        action: impl Fn(&mut SisuApp, &mut Window, &mut Context<SisuApp>) + 'static,
    ) {
        let this = cx.entity().downgrade();
        let action = Rc::new(action);
        let title: SharedString = title.into();
        let description: SharedString = description.into();
        let ok_text: SharedString = ok_text.into();
        window.open_alert_dialog(cx, move |alert, _, _| {
            let this = this.clone();
            let action = action.clone();
            alert
                .title(title.clone())
                .description(description.clone())
                .ok_text(ok_text.clone())
                .ok_variant(if danger {
                    ButtonVariant::Danger
                } else {
                    ButtonVariant::Primary
                })
                .cancel_text("Cancelar")
                .show_cancel(true)
                .on_ok(move |_, window, cx| {
                    let action = action.clone();
                    let _ = this.update(cx, |app, cx| action(app, window, cx));
                    true
                })
        });
    }

    /// Abre o seletor de arquivos e chama `then` com o arquivo escolhido.
    pub fn pick_file(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
        prompt: &str,
        then: impl FnOnce(&mut SisuApp, PathBuf, &mut Window, &mut Context<SisuApp>) + 'static,
    ) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(prompt.to_string().into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = rx.await;
            let _ = this.update_in(cx, |app, window, cx| match result {
                Ok(Ok(Some(mut paths))) if !paths.is_empty() => {
                    then(app, paths.remove(0), window, cx)
                }
                Ok(Ok(_)) => {}
                Ok(Err(err)) => app.notify_err(
                    format!("Não foi possível abrir o seletor de arquivos: {err}"),
                    window,
                    cx,
                ),
                Err(_) => {}
            });
        })
        .detach();
    }

    /// Abre o diálogo de salvar arquivo e chama `then` com o caminho escolhido.
    pub fn save_file(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
        suggested_name: &str,
        then: impl FnOnce(&mut SisuApp, PathBuf, &mut Window, &mut Context<SisuApp>) + 'static,
    ) {
        let dir = self.data_page.last_dir.clone().unwrap_or_else(default_dir);
        let rx = cx.prompt_for_new_path(&dir, Some(suggested_name));
        cx.spawn_in(window, async move |this, cx| {
            let result = rx.await;
            let _ = this.update_in(cx, |app, window, cx| match result {
                Ok(Ok(Some(path))) => {
                    app.data_page.last_dir = path.parent().map(Path::to_path_buf);
                    then(app, path, window, cx)
                }
                Ok(Ok(None)) => {}
                Ok(Err(err)) => app.notify_err(
                    format!("Não foi possível abrir o diálogo de salvar: {err}"),
                    window,
                    cx,
                ),
                Err(_) => {}
            });
        })
        .detach();
    }

    fn render_sidebar(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let current = self.page.nav();
        let theme = cx.theme();
        let mut items = div().flex().flex_col().gap_1().p_2();
        for (page, label, icon) in NAV {
            let selected = current == page;
            let item = div()
                .id(SharedString::from(format!("nav-{label}")))
                .flex()
                .items_center()
                .gap_2()
                .px_3()
                .py_2()
                .rounded_md()
                .text_sm()
                .cursor_pointer()
                .child(Icon::new(icon).small())
                .child(label);
            let item = if selected {
                item.bg(theme.sidebar_accent)
                    .text_color(theme.sidebar_accent_foreground)
                    .font_weight(FontWeight::MEDIUM)
            } else {
                item.text_color(theme.sidebar_foreground)
                    .hover(|s| s.bg(theme.sidebar_accent.opacity(0.5)))
            };
            items = items.child(item.on_click(cx.listener(move |app, _, _, cx| app.go(page, cx))));
        }
        div()
            .flex()
            .flex_col()
            .w(px(200.))
            .h_full()
            .flex_shrink_0()
            .bg(theme.sidebar)
            .border_r_1()
            .border_color(theme.sidebar_border)
            .child(
                div()
                    .px_4()
                    .py_4()
                    .flex()
                    .flex_col()
                    .child(div().text_xl().font_weight(FontWeight::BOLD).child("SISU"))
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child("Gestão de chamadas"),
                    ),
            )
            .child(items)
            .child(div().flex_1())
            .child(
                div()
                    .p_3()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(format!("Versão {}", env!("CARGO_PKG_VERSION"))),
            )
    }

    fn render_context_bar(&self, cx: &App) -> impl IntoElement {
        let d = &self.data;
        let mut parts: Vec<String> = Vec::new();
        if let Some(sel) = &d.approved {
            parts.push(sel.year.to_string());
            parts.push(sel.institution.clone());
            parts.push(sel.degree.clone());
        } else {
            parts.push("Nenhuma seleção importada".into());
        }
        let call = match d.open_call() {
            Some(c) => format!(
                "{} aberta · {}",
                c.call.title(),
                ui::plural(c.pending, "pendente", "pendentes")
            ),
            None if d.calls.is_empty() => "Sem chamadas".to_string(),
            None => "Nenhuma chamada aberta".to_string(),
        };
        let semesters: Vec<String> = d
            .semesters
            .iter()
            .map(|s| {
                let state = if s.is_closed() { "fechado" } else { "aberto" };
                format!("{}º sem. {}/{} ({state})", s.number, s.occupied, s.seats)
            })
            .collect();
        div()
            .flex()
            .items_center()
            .gap_4()
            .px_5()
            .py_2()
            .text_sm()
            .border_b_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().title_bar)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_ellipsis()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .child(parts.join(" · ")),
            )
            .child(
                div()
                    .text_color(cx.theme().muted_foreground)
                    .child(semesters.join(" · ")),
            )
            .child(div().font_weight(FontWeight::MEDIUM).child(call))
    }

    fn render_open_error(&self, cx: &App) -> impl IntoElement {
        let mut c = ui::card(cx)
            .max_w(px(640.))
            .child(ui::title("Não foi possível abrir o banco de dados"))
            .child(
                div()
                    .text_sm()
                    .child(self.open_error.clone().unwrap_or_default()),
            )
            .child(ui::muted(
                format!("Arquivo: {}", self.db_path.display()),
                cx,
            ));
        if self.legacy_db {
            c = c.child(ui::note(
                "Esta versão usa um banco novo e não converte o banco do app anterior. Abra o SISU com \
                 outro arquivo (opção -d) e importe os CSVs da seleção novamente.",
                cx,
            ));
        }
        div()
            .size_full()
            .flex()
            .justify_center()
            .items_start()
            .p_8()
            .child(c)
    }
}

pub fn default_dir() -> PathBuf {
    dirs::document_dir()
        .or_else(dirs::home_dir)
        .unwrap_or_else(|| PathBuf::from("."))
}

/// O banco do app anterior existe no lugar de sempre?
pub fn legacy_db_present() -> Option<PathBuf> {
    let p = cli::legacy_db_file();
    p.exists().then_some(p)
}

impl Render for SisuApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let body: AnyElement = if self.store.is_none() {
            self.render_open_error(cx).into_any_element()
        } else {
            let (content, scrolls) = match self.page {
                Page::Dashboard => (pages::dashboard::render(self, window, cx), true),
                Page::Candidates => (pages::candidates::render(self, window, cx), false),
                Page::Calls => (pages::calls::render(self, window, cx), true),
                Page::Call(id) => (pages::call::render(self, id, window, cx), false),
                Page::Reports => (pages::reports::render(self, window, cx), true),
                Page::Data => (pages::data::render(self, window, cx), true),
            };
            let area = div().flex_1().min_h_0().w_full();
            let area = if scrolls {
                area.id("page-scroll")
                    .overflow_y_scroll()
                    .child(content)
                    .into_any_element()
            } else {
                area.flex().flex_col().child(content).into_any_element()
            };
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .h_full()
                .child(self.render_context_bar(cx))
                .child(area)
                .into_any_element()
        };
        div()
            .size_full()
            .flex()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .child(self.render_sidebar(cx))
            .child(body)
            .child(div().absolute().size_0())
    }
}

/// Botão pequeno com ícone e rótulo.
pub fn small_button(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Button {
    Button::new(id).label(label.into()).small()
}
