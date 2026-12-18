//! Peças visuais compartilhadas pelas páginas.

use gpui_kit::component::{
    ActiveTheme as _, Selectable as _, Sizable as _,
    button::{Button, ButtonVariants as _},
    tag::Tag,
};
use gpui_kit::*;
use sisu_core::{EntryKind, Outcome, RegistrationStatus};

pub fn card(cx: &App) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_2()
        .p_4()
        .rounded_lg()
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().background)
}

pub fn page(cx: &App) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_4()
        .p_5()
        .w_full()
        .text_color(cx.theme().foreground)
}

pub fn title(text: impl Into<SharedString>) -> Div {
    div()
        .text_lg()
        .font_weight(FontWeight::SEMIBOLD)
        .child(text.into())
}

pub fn subtitle(text: impl Into<SharedString>) -> Div {
    div()
        .text_sm()
        .font_weight(FontWeight::SEMIBOLD)
        .child(text.into())
}

pub fn muted(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .text_sm()
        .text_color(cx.theme().muted_foreground)
        .child(text.into())
}

/// Um número grande com legenda.
pub fn stat(label: impl Into<SharedString>, value: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_1()
        .child(
            div()
                .text_xl()
                .font_weight(FontWeight::SEMIBOLD)
                .child(value.into()),
        )
        .child(muted(label, cx))
}

/// Barra de ocupação simples.
pub fn meter(value: i64, total: i64, cx: &App) -> Div {
    let ratio = if total > 0 {
        (value as f32 / total as f32).clamp(0., 1.)
    } else {
        0.
    };
    let color = if value > total {
        cx.theme().danger
    } else {
        cx.theme().primary
    };
    div()
        .h(px(6.))
        .w_full()
        .rounded_full()
        .bg(cx.theme().secondary)
        .child(div().h_full().rounded_full().bg(color).w(relative(ratio)))
}

/// Botão de filtro: destacado quando escolhido.
pub fn chip(id: impl Into<ElementId>, label: impl Into<SharedString>, selected: bool) -> Button {
    let b = Button::new(id)
        .label(label.into())
        .small()
        .selected(selected);
    if selected { b.primary() } else { b.ghost() }
}

pub fn status_tag(status: RegistrationStatus) -> Tag {
    let tag = match status {
        RegistrationStatus::Waitlisted => Tag::secondary(),
        RegistrationStatus::Called => Tag::info(),
        RegistrationStatus::Enrolled => Tag::success(),
        RegistrationStatus::Absent => Tag::danger(),
    };
    tag.small().child(status.label())
}

pub fn outcome_tag(kind: EntryKind, outcome: Outcome) -> Tag {
    let tag = match outcome {
        Outcome::Pending => Tag::info(),
        Outcome::Enrolled => Tag::success(),
        Outcome::Absent => Tag::danger(),
        Outcome::Declined => Tag::warning(),
    };
    tag.small().child(outcome.label(kind))
}

pub fn kind_tag(kind: EntryKind) -> Tag {
    let tag = match kind {
        EntryKind::Initial => Tag::secondary(),
        EntryKind::Waitlist => Tag::secondary().outline(),
        EntryKind::Promotion => Tag::primary().outline(),
    };
    tag.small().child(kind.label())
}

/// Linha de tabela com colunas de largura fixa em proporção.
pub fn cell(width: f32) -> Div {
    div()
        .w(relative(width))
        .flex_none()
        .min_w_0()
        .pr_2()
        .overflow_hidden()
        .whitespace_nowrap()
        .text_ellipsis()
}

pub fn table_head(cx: &App) -> Div {
    div()
        .w_full()
        .flex()
        .items_center()
        .px_3()
        .py_2()
        .text_xs()
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(cx.theme().muted_foreground)
        .bg(cx.theme().table_head)
        .border_b_1()
        .border_color(cx.theme().border)
}

pub fn table_row(ix: usize, cx: &App) -> Div {
    let bg = if ix % 2 == 1 {
        cx.theme().table_even
    } else {
        cx.theme().table
    };
    div()
        .w_full()
        .flex()
        .items_center()
        .px_3()
        .h(px(ROW_HEIGHT))
        .text_sm()
        .bg(bg)
        .border_b_1()
        .border_color(cx.theme().table_row_border)
}

pub const ROW_HEIGHT: f32 = 36.;

pub fn empty(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .flex()
        .justify_center()
        .items_center()
        .p_6()
        .text_sm()
        .text_color(cx.theme().muted_foreground)
        .child(text.into())
}

/// Aviso em destaque (amarelo) dentro de uma página ou diálogo.
pub fn note(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .p_3()
        .rounded_md()
        .text_sm()
        .bg(cx.theme().warning.opacity(0.12))
        .border_1()
        .border_color(cx.theme().warning.opacity(0.5))
        .child(text.into())
}

pub fn plural(n: impl Into<i64>, one: &str, many: &str) -> String {
    let n = n.into();
    if n == 1 {
        format!("1 {one}")
    } else {
        format!("{n} {many}")
    }
}
