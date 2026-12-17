//! Argumentos de linha de comando e log, com os mesmos nomes do app anterior.

use std::path::PathBuf;

use tracing_subscriber::EnvFilter;

pub const HELP: &str = "\
Uso: sisu [opções]

Opções:
  -o, --log-file <arquivo>   Arquivo de log (padrão: <config>/sisu/sisu.log)
  -l, --log-level <nível>    Nível de log: error, warn, info, debug, trace (padrão: info)
  -d, --db-file <arquivo>    Banco SQLite (padrão: <config>/sisu/sisu2.db)
  -h, --help                 Mostra esta ajuda
";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Args {
    pub log_file: PathBuf,
    pub log_level: String,
    pub db_file: PathBuf,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Parsed {
    Run(Args),
    Help,
}

/// Pasta de configuração do usuário + `sisu`.
pub fn config_dir() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("sisu")
}

/// O banco do app anterior (Go). Esta versão usa outro arquivo por padrão
/// para que os dois convivam.
pub fn legacy_db_file() -> PathBuf {
    config_dir().join("sisu.db")
}

impl Args {
    pub fn parse(args: impl IntoIterator<Item = String>) -> Result<Parsed, String> {
        let mut log_file = None;
        let mut log_level = "info".to_string();
        let mut db_file = None;
        let mut it = args.into_iter();
        while let Some(arg) = it.next() {
            let (flag, inline) = match arg.split_once('=') {
                Some((f, v)) if f.starts_with("--") => (f.to_string(), Some(v.to_string())),
                _ => (arg.clone(), None),
            };
            let mut value = |name: &str| -> Result<String, String> {
                match inline.clone().or_else(|| it.next()) {
                    Some(v) if !v.is_empty() => Ok(v),
                    _ => Err(format!("falta o valor de {name}")),
                }
            };
            match flag.as_str() {
                "-h" | "--help" => return Ok(Parsed::Help),
                "-o" | "--log-file" => log_file = Some(PathBuf::from(value("--log-file")?)),
                "-l" | "--log-level" => log_level = value("--log-level")?,
                "-d" | "--db-file" => db_file = Some(PathBuf::from(value("--db-file")?)),
                other => return Err(format!("opção desconhecida: {other}")),
            }
        }
        let level = log_level.to_ascii_lowercase();
        if !matches!(
            level.as_str(),
            "error" | "warn" | "info" | "debug" | "trace"
        ) {
            return Err(format!("nível de log inválido: {log_level}"));
        }
        let dir = config_dir();
        Ok(Parsed::Run(Args {
            log_file: log_file.unwrap_or_else(|| dir.join("sisu.log")),
            log_level: level,
            db_file: db_file.unwrap_or_else(|| dir.join("sisu2.db")),
        }))
    }
}

/// Liga o log em arquivo. Se o arquivo não puder ser aberto, o log vai para
/// a saída de erro.
pub fn init_logging(args: &Args) -> Option<()> {
    let filter = EnvFilter::try_new(format!("{},gpui=warn,gpui_component=warn", args.log_level))
        .unwrap_or_else(|_| EnvFilter::new("info"));
    if let Some(parent) = args.log_file.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    match std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&args.log_file)
    {
        Ok(file) => {
            tracing_subscriber::fmt()
                .with_env_filter(filter)
                .with_ansi(false)
                .with_writer(std::sync::Mutex::new(file))
                .init();
        }
        Err(err) => {
            tracing_subscriber::fmt()
                .with_env_filter(filter)
                .with_writer(std::io::stderr)
                .init();
            tracing::warn!(%err, path = %args.log_file.display(), "não foi possível abrir o arquivo de log");
        }
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<Parsed, String> {
        Args::parse(args.iter().map(|s| s.to_string()))
    }

    #[test]
    fn defaults_and_flags() {
        let Parsed::Run(a) = parse(&[]).unwrap() else {
            panic!()
        };
        assert!(a.db_file.ends_with("sisu/sisu2.db"));
        assert_eq!(a.log_level, "info");
        let Parsed::Run(a) =
            parse(&["-d", "/tmp/x.db", "--log-level=DEBUG", "-o", "/tmp/l"]).unwrap()
        else {
            panic!()
        };
        assert_eq!(a.db_file, PathBuf::from("/tmp/x.db"));
        assert_eq!(a.log_level, "debug");
        assert_eq!(a.log_file, PathBuf::from("/tmp/l"));
        assert_eq!(parse(&["--help"]).unwrap(), Parsed::Help);
        assert!(parse(&["-d"]).is_err());
        assert!(parse(&["-x"]).is_err());
        assert!(parse(&["-l", "verbose"]).is_err());
    }
}
