//! Leitura do CSV exportado pelo SISU.
//!
//! O arquivo tem peculiaridades tratadas antes da leitura:
//! - pode começar com BOM UTF-8;
//! - as quebras de linha podem ser CR (`\r`) em vez de LF;
//! - o cabeçalho é separado por vírgulas e os valores por ponto e vírgula;
//! - alguns campos têm aspas e outros não.

use std::collections::HashMap;
use std::io::ErrorKind;
use std::path::Path;

use crate::error::{Error, Result};
use crate::model::{Candidate, Score, SelectionKind, TimeSlot};

/// Uma linha do arquivo, já validada.
#[derive(Debug, Clone, PartialEq)]
pub struct ParsedRegistration {
    pub enrollment_id: String,
    pub option: i64,
    pub languages_score: Score,
    pub humanities_score: Score,
    pub natural_sciences_score: Score,
    pub mathematics_score: Score,
    pub essay_score: Score,
    pub composite_score: Score,
    pub ranking: i64,
    pub candidate: Candidate,
    pub time_slot: TimeSlot,
    pub quota: String,
    pub seats: i64,
    pub minimum_score: Score,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ParsedSelection {
    pub kind: SelectionKind,
    pub name: String,
    pub year: i32,
    pub institution: String,
    pub degree: String,
    pub registrations: Vec<ParsedRegistration>,
}

pub fn parse_file(path: &Path, kind: SelectionKind, year: i32) -> Result<ParsedSelection> {
    let bytes = std::fs::read(path).map_err(|e| match e.kind() {
        ErrorKind::NotFound => Error::FileNotFound(path.to_path_buf()),
        ErrorKind::PermissionDenied => Error::PermissionDenied(path.to_path_buf()),
        _ => Error::FileOpen(e),
    })?;
    let name = path.to_string_lossy().into_owned();
    parse_bytes(&bytes, &name, kind, year)
}

pub fn parse_bytes(
    bytes: &[u8],
    name: &str,
    kind: SelectionKind,
    year: i32,
) -> Result<ParsedSelection> {
    let text = String::from_utf8_lossy(bytes);
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    if text.trim().is_empty() {
        return Err(Error::FileEmpty);
    }
    let sanitized = sanitize(text);

    let mut reader = csv::ReaderBuilder::new()
        .delimiter(b';')
        .flexible(true)
        .has_headers(true)
        .from_reader(sanitized.as_bytes());

    let headers: HashMap<String, usize> = reader
        .headers()
        .map_err(|e| Error::FileParse(e.to_string()))?
        .iter()
        .enumerate()
        .map(|(i, h)| (h.trim().trim_matches('"').to_string(), i))
        .collect();

    let mut registrations = Vec::new();
    let mut institution = String::new();
    let mut degree = String::new();
    for (i, record) in reader.records().enumerate() {
        let record = record.map_err(|e| Error::FileParse(e.to_string()))?;
        if record.iter().all(|f| f.trim().is_empty()) {
            continue;
        }
        let row = Row {
            headers: &headers,
            record: &record,
            line: i + 1,
        };
        if registrations.is_empty() {
            institution = row.get("SG_IES");
            degree = row.get("NO_CURSO");
        }
        let reg = row.parse()?;
        // Na lista de aprovados a classificação decide o semestre: sem ela o
        // aluno cairia no 1º semestre por engano.
        if kind == SelectionKind::Approved && reg.ranking <= 0 {
            return Err(row.invalid(
                "NU_CLASSIFICACAO",
                "vazio ou zero, obrigatório na lista de aprovados",
            ));
        }
        registrations.push(reg);
    }
    if registrations.is_empty() {
        return Err(Error::NoRegistrationsFound);
    }

    Ok(ParsedSelection {
        kind,
        name: name.to_string(),
        year,
        institution,
        degree,
        registrations,
    })
}

/// Troca as vírgulas do cabeçalho por ponto e vírgula e normaliza as quebras
/// de linha para LF.
fn sanitize(text: &str) -> String {
    let end = text.find(['\r', '\n']).unwrap_or(text.len());
    let (header, rest) = text.split_at(end);
    let mut out = String::with_capacity(text.len());
    out.push_str(&header.replace(',', ";"));
    out.push_str(&rest.replace("\r\n", "\n").replace('\r', "\n"));
    out
}

struct Row<'a> {
    headers: &'a HashMap<String, usize>,
    record: &'a csv::StringRecord,
    line: usize,
}

impl Row<'_> {
    fn get(&self, column: &str) -> String {
        self.headers
            .get(column)
            .and_then(|&i| self.record.get(i))
            .map(|v| v.trim().to_string())
            .unwrap_or_default()
    }

    fn invalid(&self, field: &'static str, reason: impl Into<String>) -> Error {
        Error::LineMapping {
            line: self.line,
            field,
            reason: reason.into(),
        }
    }

    fn score(&self, column: &'static str, empty_as_zero: bool) -> Result<Score> {
        let mut value = self.get(column);
        if value.is_empty() && empty_as_zero {
            value = "0".into();
        }
        value
            .replace(',', ".")
            .parse::<f32>()
            .map(Score::from_f32)
            .map_err(|_| self.invalid(column, format!("nota \"{value}\"")))
    }

    fn int(&self, column: &'static str, empty_as_zero: bool) -> Result<i64> {
        let mut value = self.get(column);
        if value.is_empty() && empty_as_zero {
            value = "0".into();
        }
        value
            .parse::<i64>()
            .map_err(|_| self.invalid(column, format!("número \"{value}\"")))
    }

    fn parse(&self) -> Result<ParsedRegistration> {
        let time_slot = match self.get("DS_TURNO").as_str() {
            "Matutino" => TimeSlot::Morning,
            "Noturno" => TimeSlot::Evening,
            other => return Err(self.invalid("DS_TURNO", format!("turno \"{other}\""))),
        };
        // A lista de espera traz nota de corte e classificação vazias.
        let minimum_score = self.score("NU_NOTACORTE_CONCORRIDA", true)?;
        let seats = self.int("QT_VAGAS_CONCORRENCIA", false)?;
        if seats % 2 != 0 {
            return Err(Error::OddSeatsCount {
                line: self.line,
                count: seats,
            });
        }
        let enrollment_id = self.get("CO_INSCRICAO_ENEM");
        if enrollment_id.is_empty() {
            return Err(self.invalid("CO_INSCRICAO_ENEM", "vazio"));
        }
        let cpf = self.get("NU_CPF_INSCRITO");
        if cpf.is_empty() {
            return Err(self.invalid("NU_CPF_INSCRITO", "vazio"));
        }
        let quota = self.get("NO_MODALIDADE_CONCORRENCIA");
        if quota.is_empty() {
            return Err(self.invalid("NO_MODALIDADE_CONCORRENCIA", "vazio"));
        }

        Ok(ParsedRegistration {
            enrollment_id,
            option: self.int("ST_OPCAO", false)?,
            languages_score: self.score("NU_NOTA_L", false)?,
            humanities_score: self.score("NU_NOTA_CH", false)?,
            natural_sciences_score: self.score("NU_NOTA_CN", false)?,
            mathematics_score: self.score("NU_NOTA_M", false)?,
            essay_score: self.score("NU_NOTA_R", false)?,
            composite_score: self.score("NU_NOTA_CANDIDATO", false)?,
            ranking: self.int("NU_CLASSIFICACAO", true)?,
            candidate: Candidate {
                id: 0,
                cpf,
                name: self.get("NO_INSCRITO"),
                social_name: self.get("NO_SOCIAL"),
                birthdate: self.get("DT_NASCIMENTO"),
                sex: self.get("TP_SEXO"),
                mother_name: self.get("NO_MAE"),
                address_line: self.get("DS_LOGRADOURO"),
                address_line2: self.get("DS_COMPLEMENTO"),
                house_number: self.get("NU_ENDERECO"),
                neighborhood: self.get("NO_BAIRRO"),
                municipality: self.get("NO_MUNICIPIO"),
                state: self.get("SG_UF_INSCRITO"),
                cep: self.get("NU_CEP"),
                email: self.get("DS_EMAIL"),
                phone1: self.get("NU_FONE1"),
                phone2: self.get("NU_FONE2"),
            },
            time_slot,
            quota,
            seats,
            minimum_score,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEADER: &str = "NU_ETAPA,DS_TURNO,QT_VAGAS_CONCORRENCIA,CO_INSCRICAO_ENEM,NO_INSCRITO,NU_CPF_INSCRITO,NU_NOTA_L,NU_NOTA_CH,NU_NOTA_CN,NU_NOTA_M,NU_NOTA_R,ST_OPCAO,NO_MODALIDADE_CONCORRENCIA,NU_NOTA_CANDIDATO,NU_NOTACORTE_CONCORRIDA,NU_CLASSIFICACAO,SG_IES,NO_CURSO";

    fn line(turno: &str, seats: &str, id: &str, ranking: &str) -> String {
        format!(
            "1;{turno};{seats};{id};Fulano;{id};600,5;600;600;600;700;1;Ampla concorrência;655,16;;{ranking};FAETERJ-Rio;ANÁLISE"
        )
    }

    #[test]
    fn parses_cr_line_endings_and_bom() {
        let text = format!(
            "\u{feff}{HEADER}\r{}\r{}\r",
            line("Matutino", "4", "1", "1"),
            line("Noturno", "4", "2", "")
        );
        let parsed = parse_bytes(text.as_bytes(), "a.csv", SelectionKind::Waitlist, 2026).unwrap();
        assert_eq!(parsed.registrations.len(), 2);
        assert_eq!(parsed.institution, "FAETERJ-Rio");
        assert_eq!(parsed.degree, "ANÁLISE");
        let r = &parsed.registrations[0];
        assert_eq!(r.composite_score, Score(65516));
        assert_eq!(r.languages_score, Score(60050));
        assert_eq!(r.minimum_score, Score(0));
        assert_eq!(r.time_slot, TimeSlot::Morning);
        assert_eq!(parsed.registrations[1].ranking, 0);
        assert_eq!(parsed.registrations[1].time_slot, TimeSlot::Evening);
    }

    #[test]
    fn decimal_commas_survive_lf_files() {
        let text = format!("{HEADER}\n{}\n", line("Matutino", "4", "1", "1"));
        let parsed = parse_bytes(text.as_bytes(), "a.csv", SelectionKind::Approved, 2026).unwrap();
        assert_eq!(parsed.registrations[0].composite_score, Score(65516));
    }

    #[test]
    fn approved_without_ranking_is_rejected() {
        for ranking in ["", "0"] {
            let text = format!(
                "{HEADER}\n{}\n{}\n",
                line("Matutino", "4", "1", "1"),
                line("Matutino", "4", "2", ranking)
            );
            let err =
                parse_bytes(text.as_bytes(), "a.csv", SelectionKind::Approved, 2026).unwrap_err();
            assert!(matches!(
                err,
                Error::LineMapping {
                    line: 2,
                    field: "NU_CLASSIFICACAO",
                    ..
                }
            ));
        }
        // Na lista de espera a classificação pode faltar.
        let text = format!("{HEADER}\n{}\n", line("Matutino", "4", "1", ""));
        assert!(parse_bytes(text.as_bytes(), "w.csv", SelectionKind::Waitlist, 2026).is_ok());
    }

    #[test]
    fn odd_seats_are_rejected_with_line() {
        let text = format!("{HEADER}\n{}\n", line("Matutino", "5", "1", "1"));
        let err = parse_bytes(text.as_bytes(), "a.csv", SelectionKind::Approved, 2026).unwrap_err();
        assert!(matches!(err, Error::OddSeatsCount { line: 1, count: 5 }));
    }

    #[test]
    fn invalid_period_is_line_mapping() {
        let text = format!("{HEADER}\n{}\n", line("Vespertino", "4", "1", "1"));
        let err = parse_bytes(text.as_bytes(), "a.csv", SelectionKind::Approved, 2026).unwrap_err();
        assert!(matches!(
            err,
            Error::LineMapping {
                line: 1,
                field: "DS_TURNO",
                ..
            }
        ));
    }

    #[test]
    fn empty_and_header_only() {
        assert!(matches!(
            parse_bytes(b"", "a", SelectionKind::Approved, 1),
            Err(Error::FileEmpty)
        ));
        assert!(matches!(
            parse_bytes(HEADER.as_bytes(), "a", SelectionKind::Approved, 1),
            Err(Error::NoRegistrationsFound)
        ));
    }
}
