//! Regra pura de quem uma nova chamada convoca.
//!
//! Para cada curso (turno × cota), as vagas livres de cada semestre aberto são
//! `vagas por semestre − ocupadas`. A lista de espera preenche primeiro as
//! vagas do 1º semestre e depois as do 2º, na ordem de convocação
//! (classificação; sem classificação por último; empate pela maior nota).
//!
//! Subir alunos do 2º para o 1º semestre não é feito aqui: é uma ação do
//! operador dentro de uma chamada aberta (ver `Sisu::offer_promotion`). Se
//! ainda há quem possa subir, o operador reabre a última chamada e convida
//! antes de criar a próxima, porque depois a anterior não pode ser reaberta.
//! Fechar o 1º semestre não guarda vagas para quem sobe: ninguém mais sobe e
//! a lista de espera só preenche o 2º.

use crate::model::{Score, call_order};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    pub registration_id: i64,
    pub ranking: i64,
    pub composite_score: Score,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Course {
    pub id: i64,
    pub seats_per_semester: i64,
    /// Ocupadas por semestre (convocadas, matriculadas e convites pendentes).
    pub occupied: [i64; 2],
    /// Inscrições da lista de espera ainda não convocadas.
    pub waitlist: Vec<Candidate>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Result {
    pub course_id: i64,
    pub vacancies: [i64; 2],
    /// Ids convocados por semestre, na ordem de convocação.
    pub waitlist: [Vec<i64>; 2],
}

pub fn plan(open: [bool; 2], courses: &[Course]) -> Vec<Result> {
    courses
        .iter()
        .map(|course| {
            let mut vacancies = [0; 2];
            for s in 0..2 {
                if open[s] {
                    vacancies[s] = (course.seats_per_semester - course.occupied[s]).max(0);
                }
            }
            let mut queue: Vec<&Candidate> = course.waitlist.iter().collect();
            queue.sort_by(|a, b| {
                call_order(
                    (a.ranking, a.composite_score, a.registration_id),
                    (b.ranking, b.composite_score, b.registration_id),
                )
            });
            let mut queue = queue.into_iter();
            let mut waitlist: [Vec<i64>; 2] = Default::default();
            for s in 0..2 {
                for _ in 0..vacancies[s] {
                    match queue.next() {
                        Some(c) => waitlist[s].push(c.registration_id),
                        None => break,
                    }
                }
            }
            Result {
                course_id: course.id,
                vacancies,
                waitlist,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cand(id: i64, ranking: i64, score: i64) -> Candidate {
        Candidate {
            registration_id: id,
            ranking,
            composite_score: Score(score),
        }
    }

    #[test]
    fn fills_first_semester_then_second() {
        let course = Course {
            id: 1,
            seats_per_semester: 2,
            occupied: [1, 0],
            waitlist: vec![
                cand(10, 3, 0),
                cand(11, 1, 0),
                cand(12, 2, 0),
                cand(13, 4, 0),
            ],
        };
        let r = &plan([true, true], &[course])[0];
        assert_eq!(r.vacancies, [1, 2]);
        assert_eq!(r.waitlist, [vec![11], vec![12, 10]]);
    }

    #[test]
    fn closed_first_semester_sends_waitlist_to_second() {
        let course = Course {
            id: 1,
            seats_per_semester: 2,
            occupied: [0, 1],
            waitlist: vec![cand(10, 1, 0), cand(11, 2, 0)],
        };
        let r = &plan([false, true], &[course])[0];
        assert_eq!(r.vacancies, [0, 1]);
        assert_eq!(r.waitlist, [vec![], vec![10]]);
    }

    #[test]
    fn unranked_go_last_and_ties_by_score() {
        let course = Course {
            id: 1,
            seats_per_semester: 3,
            occupied: [0, 3],
            waitlist: vec![cand(1, 0, 900), cand(2, 0, 950), cand(3, 5, 100)],
        };
        let r = &plan([true, true], &[course])[0];
        assert_eq!(r.waitlist[0], vec![3, 2, 1]);
    }

    #[test]
    fn over_occupied_course_has_no_vacancies() {
        let course = Course {
            id: 1,
            seats_per_semester: 1,
            occupied: [3, 0],
            waitlist: vec![],
        };
        assert_eq!(plan([true, true], &[course])[0].vacancies, [0, 1]);
    }
}
