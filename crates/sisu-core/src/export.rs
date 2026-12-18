//! Exportação CSV dos matriculados (mesmas colunas do app anterior).

use std::path::Path;

use crate::error::{Error, Result};
use crate::model::Registration;

pub const HEADER: [&str; 29] = [
    "CPF",
    "NOME",
    "NOME_SOCIAL",
    "DATA_NASCIMENTO",
    "SEXO",
    "NOME_MAE",
    "ENDERECO",
    "COMPLEMENTO",
    "NUMERO",
    "BAIRRO",
    "MUNICIPIO",
    "UF",
    "CEP",
    "EMAIL",
    "TELEFONE1",
    "TELEFONE2",
    "INSCRICAO_ENEM",
    "OPCAO",
    "NOTA_LINGUAGENS",
    "NOTA_HUMANAS",
    "NOTA_NATUREZA",
    "NOTA_MATEMATICA",
    "NOTA_REDACAO",
    "NOTA_FINAL",
    "CLASSIFICACAO",
    "SITUACAO",
    "TURNO",
    "MODALIDADE",
    "SEMESTRE",
];

pub fn write_enrolled<W: std::io::Write>(out: W, registrations: &[Registration]) -> Result<()> {
    let mut w = csv::Writer::from_writer(out);
    let csv_err = |e: csv::Error| Error::Io(std::io::Error::other(e.to_string()));
    w.write_record(HEADER).map_err(csv_err)?;
    for r in registrations {
        let c = &r.candidate;
        w.write_record([
            c.cpf.clone(),
            c.name.clone(),
            c.social_name.clone(),
            c.birthdate.clone(),
            c.sex.clone(),
            c.mother_name.clone(),
            c.address_line.clone(),
            c.address_line2.clone(),
            c.house_number.clone(),
            c.neighborhood.clone(),
            c.municipality.clone(),
            c.state.clone(),
            c.cep.clone(),
            c.email.clone(),
            c.phone1.clone(),
            c.phone2.clone(),
            r.enrollment_id.clone(),
            r.option.to_string(),
            r.languages_score.to_string(),
            r.humanities_score.to_string(),
            r.natural_sciences_score.to_string(),
            r.mathematics_score.to_string(),
            r.essay_score.to_string(),
            r.composite_score.to_string(),
            r.ranking.to_string(),
            r.status().export_label().to_string(),
            r.course.time_slot.label().to_string(),
            r.course.quota.clone(),
            r.semester().unwrap_or(0).to_string(),
        ])
        .map_err(csv_err)?;
    }
    w.flush()?;
    Ok(())
}

pub fn export_enrolled(path: &Path, registrations: &[Registration]) -> Result<()> {
    let file = std::fs::File::create(path)?;
    write_enrolled(std::io::BufWriter::new(file), registrations)
}
