//! Cria um banco de demonstração com dados fictícios.
//!
//! `cargo run -p sisu-core --example demo -- /tmp/demo.db [etapa]`
//!
//! Etapas: `importado` (só a 1ª chamada aberta), `chamada` (1ª chamada com
//! matrículas, faltas e um convite para subir; padrão), `espera` (1ª chamada
//! fechada e a 2ª aberta), `previa` (1ª chamada fechada sem convites para
//! subir, para ver na prévia da 2ª os convites que ela faria).

use std::fmt::Write as _;

use sisu_core::{EntryKind, Outcome, SelectionKind, Sisu};

const HEADER: &str = "NU_ETAPA,CO_IES,NO_IES,SG_IES,SG_UF_IES,NO_CAMPUS,CO_IES_CURSO,NO_CURSO,DS_TURNO,DS_FORMACAO,QT_VAGAS_CONCORRENCIA,CO_INSCRICAO_ENEM,NO_INSCRITO,NO_SOCIAL,NU_CPF_INSCRITO,DT_NASCIMENTO,TP_SEXO,NU_RG,NO_MAE,DS_LOGRADOURO,NU_ENDERECO,DS_COMPLEMENTO,SG_UF_INSCRITO,NO_MUNICIPIO,NO_BAIRRO,NU_CEP,NU_FONE1,NU_FONE2,DS_EMAIL,NU_NOTA_L,NU_NOTA_CH,NU_NOTA_CN,NU_NOTA_M,NU_NOTA_R,CO_CURSO_INSCRICAO,ST_OPCAO,NO_MODALIDADE_CONCORRENCIA,ST_BONUS_PERC,QT_BONUS_PERCENTUAL,NO_ACAO_AFIRMATIVA_BONUS,NO_ACAO_AFIRMATIVA_PROPRIA_IES,NU_NOTA_CANDIDATO,NU_NOTACORTE_CONCORRIDA,NU_CLASSIFICACAO";

const FIRST: [&str; 24] = [
    "Ana", "Bruno", "Camila", "Diego", "Eduarda", "Felipe", "Gabriela", "Henrique", "Isabela",
    "João", "Larissa", "Lucas", "Mariana", "Mateus", "Natália", "Otávio", "Paula", "Rafael",
    "Sofia", "Thiago", "Vitória", "Gustavo", "Beatriz", "Caio",
];
const LAST: [&str; 16] = [
    "Silva",
    "Santos",
    "Oliveira",
    "Souza",
    "Rodrigues",
    "Ferreira",
    "Alves",
    "Pereira",
    "Lima",
    "Gomes",
    "Costa",
    "Ribeiro",
    "Martins",
    "Carvalho",
    "Almeida",
    "Lopes",
];
const COURSES: [(&str, &str, i64); 6] = [
    ("Matutino", "Ampla concorrência", 20),
    (
        "Matutino",
        "Candidatos que cursaram o ensino médio em escola pública",
        10,
    ),
    (
        "Matutino",
        "Pretos, pardos e indígenas de escola pública",
        6,
    ),
    ("Noturno", "Ampla concorrência", 20),
    (
        "Noturno",
        "Candidatos que cursaram o ensino médio em escola pública",
        10,
    ),
    ("Noturno", "Pretos, pardos e indígenas de escola pública", 6),
];

fn csv(waitlist: bool, seq: &mut u64) -> String {
    let mut out = String::from(HEADER);
    out.push('\n');
    let etapa = if waitlist {
        "LISTA DE ESPERA"
    } else {
        "CHAMADA REGULAR"
    };
    for (slot, quota, seats) in COURSES {
        let (from, count) = if waitlist {
            (seats + 1, seats)
        } else {
            (1, seats)
        };
        for ranking in from..from + count {
            *seq += 1;
            let n = *seq;
            let name = format!(
                "{} {} {}",
                FIRST[(n * 7 % 24) as usize],
                LAST[(n * 5 % 16) as usize],
                LAST[(n * 11 % 16) as usize]
            );
            let score = 780.0 - ranking as f64 * 3.7 - (n % 7) as f64;
            let _ = writeln!(
                out,
                "{etapa};5016;FACULDADE DE EXEMPLO;FAETERJ-Rio;RJ;Sede;96819;ANÁLISE E DESENVOLVIMENTO DE SISTEMAS;{slot};Tecnológico;{seats};{enem};{name};;{cpf:011};2005-04-0{d} 00:00:00;{sex};;Mãe de {first};Rua das Flores;{n};;RJ;Rio de Janeiro;Centro;20000{n:03};21999{n:06};;aluno{n}@exemplo.com;{s1:.1};{s2:.1};{s3:.1};{s4:.1};{s5:.1};1;1;{quota};NÃO;;;;{score:.2};650.00;{ranking}",
                enem = 240_000_000_000u64 + n,
                cpf = 10_000_000_000u64 + n * 7919,
                d = n % 9 + 1,
                sex = if n.is_multiple_of(2) { "F" } else { "M" },
                first = FIRST[(n * 3 % 24) as usize],
                s1 = score - 10.0,
                s2 = score + 5.0,
                s3 = score - 20.0,
                s4 = score + 15.0,
                s5 = score + 40.0,
            );
        }
    }
    out
}

fn main() {
    let mut args = std::env::args().skip(1);
    let path = args.next().unwrap_or_else(|| "demo.db".into());
    let stage = args.next().unwrap_or_else(|| "chamada".into());
    let _ = std::fs::remove_file(&path);
    let dir = std::env::temp_dir().join(format!("sisu-demo-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut seq = 0;
    std::fs::write(dir.join("aprovados.csv"), csv(false, &mut seq)).unwrap();
    std::fs::write(dir.join("espera.csv"), csv(true, &mut seq)).unwrap();

    let mut s = Sisu::open(path.as_ref()).unwrap();
    s.load_selection(SelectionKind::Approved, 2026, &dir.join("aprovados.csv"))
        .unwrap();
    if stage == "importado" {
        return;
    }
    s.load_selection(SelectionKind::Waitlist, 2026, &dir.join("espera.csv"))
        .unwrap();
    let call = s.calls().unwrap()[0].call.id;
    let entries = s.call_entries(call).unwrap();
    for (i, e) in entries.iter().enumerate() {
        let outcome = match i % 11 {
            3 => Outcome::Absent,
            7 if stage == "chamada" => Outcome::Pending,
            _ => Outcome::Enrolled,
        };
        s.set_outcome(call, e.entry.registration_id, e.entry.kind, outcome)
            .unwrap();
    }
    if stage == "previa" {
        // 1ª chamada fechada sem convites: a prévia da 2ª convida os alunos do
        // 2º para as vagas livres do 1º antes da lista de espera.
        s.close_call(call).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        println!("Banco de demonstração criado em {path} (etapa: {stage}).");
        return;
    }
    // Um convite para subir em cada curso com vaga no 1º semestre.
    for p in s.promotion_options(call).unwrap() {
        if let Some(r) = p.eligible.first() {
            s.offer_promotion(call, r.id).unwrap();
            if stage == "espera" {
                s.set_outcome(call, r.id, EntryKind::Promotion, Outcome::Enrolled)
                    .unwrap();
            }
        }
    }
    if stage == "espera" {
        s.close_call(call).unwrap();
        s.create_call().unwrap();
    }
    let _ = std::fs::remove_dir_all(&dir);
    println!("Banco de demonstração criado em {path} (etapa: {stage}).");
}
