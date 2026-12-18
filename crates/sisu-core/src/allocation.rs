//! Regra pura de quem uma nova chamada convoca.
//!
//! Para cada curso (turno × cota), as vagas livres de cada semestre aberto são
//! `vagas por semestre − ocupadas`. As vagas livres do 1º semestre vão
//! primeiro, como convites para subir, aos alunos matriculados no 2º que ainda
//! podem subir, na ordem que o chamador passar (aprovados antes da lista de
//! espera). O que sobra do 1º e as vagas do 2º vão para a lista de espera, 1º
//! semestre antes do 2º, na ordem de convocação (classificação; sem
//! classificação por último; empate pela maior nota).
//!
//! Um convite reserva a vaga do 1º até o aluno responder. Se ele aceita, a vaga
//! dele no 2º fica livre para a chamada seguinte; se recusa, não é convidado de
//! novo e a vaga do 1º volta para a chamada seguinte. Assim, se todos do 2º
//! recusarem, a lista de espera acaba preenchendo o 1º.
//!
//! Com o 1º semestre fechado ninguém sobe e a lista de espera só preenche o 2º.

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
    /// Alunos matriculados no 2º que podem subir, já na ordem do convite.
    pub promotable: Vec<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Result {
    pub course_id: i64,
    pub vacancies: [i64; 2],
    /// Alunos do 2º convidados a subir para vagas do 1º.
    pub promotions: Vec<i64>,
    /// Ids convocados da lista de espera por semestre, na ordem de convocação.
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
            let promotions: Vec<i64> = course
                .promotable
                .iter()
                .take(vacancies[0] as usize)
                .copied()
                .collect();
            let mut left = vacancies;
            left[0] -= promotions.len() as i64;
            let mut queue = queue.into_iter();
            let mut waitlist: [Vec<i64>; 2] = Default::default();
            for s in 0..2 {
                for _ in 0..left[s] {
                    match queue.next() {
                        Some(c) => waitlist[s].push(c.registration_id),
                        None => break,
                    }
                }
            }
            Result {
                course_id: course.id,
                vacancies,
                promotions,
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
            promotable: vec![],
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
            promotable: vec![20],
        };
        let r = &plan([false, true], &[course])[0];
        assert_eq!(r.vacancies, [0, 1]);
        assert!(r.promotions.is_empty());
        assert_eq!(r.waitlist, [vec![], vec![10]]);
    }

    #[test]
    fn unranked_go_last_and_ties_by_score() {
        let course = Course {
            id: 1,
            seats_per_semester: 3,
            occupied: [0, 3],
            waitlist: vec![cand(1, 0, 900), cand(2, 0, 950), cand(3, 5, 100)],
            promotable: vec![],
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
            promotable: vec![],
        };
        assert_eq!(plan([true, true], &[course])[0].vacancies, [0, 1]);
    }

    #[test]
    fn second_semester_students_get_first_semester_seats_before_waitlist() {
        let course = Course {
            id: 1,
            seats_per_semester: 3,
            occupied: [1, 2],
            waitlist: vec![cand(10, 1, 0), cand(11, 2, 0), cand(12, 3, 0)],
            promotable: vec![21, 20],
        };
        let r = &plan([true, true], &[course])[0];
        assert_eq!(r.vacancies, [2, 1]);
        assert_eq!(r.promotions, vec![21, 20]);
        assert_eq!(r.waitlist, [vec![], vec![10]]);
    }

    #[test]
    fn waitlist_takes_first_semester_seats_left_after_promotions() {
        let course = Course {
            id: 1,
            seats_per_semester: 3,
            occupied: [0, 3],
            waitlist: vec![cand(10, 1, 0), cand(11, 2, 0), cand(12, 3, 0)],
            promotable: vec![20],
        };
        let r = &plan([true, true], &[course])[0];
        assert_eq!(r.promotions, vec![20]);
        assert_eq!(r.waitlist, [vec![10, 11], vec![]]);
    }
}
