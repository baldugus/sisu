//! SISU: interface gráfica em GPUI.

// No Windows, a versão de release abre sem janela de console. A de
// desenvolvimento mantém o console para os logs.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod cli;
mod pages;
mod ui;

use gpui_kit::*;

fn main() {
    let args = match cli::Args::parse(std::env::args().skip(1)) {
        Ok(cli::Parsed::Run(args)) => args,
        Ok(cli::Parsed::Help) => {
            print!("{}", cli::HELP);
            return;
        }
        Err(message) => {
            eprintln!("sisu: {message}\n\n{}", cli::HELP);
            std::process::exit(2);
        }
    };
    cli::init_logging(&args);
    tracing::info!(db = %args.db_file.display(), log = %args.log_file.display(), "iniciando o SISU");

    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(move |cx| {
            gpui_kit::init(cx);
            gpui_kit::component::set_locale("pt-BR");
            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();

            let bounds = Bounds::centered(None, size(px(1024.), px(768.)), cx);
            let options = WindowOptions {
                titlebar: Some(TitlebarOptions {
                    title: Some("sisu".into()),
                    ..Default::default()
                }),
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(800.), px(600.))),
                app_id: Some("sisu".into()),
                ..Default::default()
            };
            let db_file = args.db_file.clone();
            gpui_kit::open_window(options, cx, move |window, cx| {
                cx.new(|cx| app::SisuApp::new(db_file, window, cx))
            })
            .detach_and_log_err(cx);
            cx.activate(true);
        });
}
