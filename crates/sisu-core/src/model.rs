//! Tipos de domínio do SISU.
//!
//! O ciclo de admissão é anual: uma lista de aprovados (que abre a chamada 1)
//! e, opcionalmente, uma lista de espera. As vagas de cada curso são divididas
//! igualmente entre os dois semestres. Tudo o que acontece no ciclo fica
//! registrado em [`CallEntry`]s, que pertencem à chamada que as criou; por isso
//! excluir uma chamada desfaz todos os seus efeitos.

use std::fmt;

/// Turno de um curso.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum TimeSlot {
    Morning,
    Evening,
}

impl TimeSlot {
    pub const ALL: [TimeSlot; 2] = [TimeSlot::Morning, TimeSlot::Evening];

    pub fn as_str(self) -> &'static str {
        match self {
            TimeSlot::Morning => "morning",
            TimeSlot::Evening => "evening",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "morning" => Some(TimeSlot::Morning),
            "evening" => Some(TimeSlot::Evening),
            _ => None,
        }
    }

    /// Nome usado na interface e na exportação ("Matutino", "Noturno").
    pub fn label(self) -> &'static str {
        match self {
            TimeSlot::Morning => "Matutino",
            TimeSlot::Evening => "Noturno",
        }
    }

    /// Nome usado nos cabeçalhos dos PDFs ("MATUTINO", "NOTURNO").
    pub fn upper_label(self) -> &'static str {
        match self {
            TimeSlot::Morning => "MATUTINO",
            TimeSlot::Evening => "NOTURNO",
        }
    }
}

/// Tipo de seleção importada.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SelectionKind {
    Approved,
    Waitlist,
}

impl SelectionKind {
    pub fn as_str(self) -> &'static str {
        match self {
            SelectionKind::Approved => "approved",
            SelectionKind::Waitlist => "waitlist",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "approved" => Some(SelectionKind::Approved),
            "waitlist" => Some(SelectionKind::Waitlist),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            SelectionKind::Approved => "Lista de aprovados",
            SelectionKind::Waitlist => "Lista de espera",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CallStatus {
    /// A chamada está aberta: as situações das inscrições podem mudar.
    Calling,
    Done,
}

impl CallStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            CallStatus::Calling => "calling",
            CallStatus::Done => "done",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "calling" => Some(CallStatus::Calling),
            "done" => Some(CallStatus::Done),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            CallStatus::Calling => "Aberta",
            CallStatus::Done => "Fechada",
        }
    }
}

/// Como a inscrição entrou na chamada.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EntryKind {
    /// Lista de aprovados, colocada pela importação na chamada 1.
    Initial,
    /// Convocada da lista de espera.
    Waitlist,
    /// Aluno do 2º semestre convidado a subir para uma vaga do 1º.
    Promotion,
}

impl EntryKind {
    pub fn as_str(self) -> &'static str {
        match self {
            EntryKind::Initial => "initial",
            EntryKind::Waitlist => "waitlist",
            EntryKind::Promotion => "promotion",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "initial" => Some(EntryKind::Initial),
            "waitlist" => Some(EntryKind::Waitlist),
            "promotion" => Some(EntryKind::Promotion),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            EntryKind::Initial => "Lista de aprovados",
            EntryKind::Waitlist => "Lista de espera",
            EntryKind::Promotion => "Do 2º semestre",
        }
    }
}

/// O que aconteceu com a inscrição numa chamada.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Outcome {
    Pending,
    Enrolled,
    /// Faltou (somente convocações da lista de aprovados ou de espera).
    Absent,
    /// Recusou subir para o 1º semestre (somente convites de adiantamento).
    Declined,
}

impl Outcome {
    pub fn as_str(self) -> &'static str {
        match self {
            Outcome::Pending => "pending",
            Outcome::Enrolled => "enrolled",
            Outcome::Absent => "absent",
            Outcome::Declined => "declined",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "pending" => Some(Outcome::Pending),
            "enrolled" => Some(Outcome::Enrolled),
            "absent" => Some(Outcome::Absent),
            "declined" => Some(Outcome::Declined),
            _ => None,
        }
    }

    /// Rótulo da situação para o tipo de convocação.
    pub fn label(self, kind: EntryKind) -> &'static str {
        match (kind, self) {
            (EntryKind::Promotion, Outcome::Pending) => "Convidado(a)",
            (EntryKind::Promotion, Outcome::Enrolled) => "Aceitou",
            (EntryKind::Promotion, Outcome::Declined) => "Recusou",
            (_, Outcome::Pending) => "Convocado(a)",
            (_, Outcome::Enrolled) => "Matriculado(a)",
            (_, Outcome::Absent) => "Faltoso(a)",
            (_, Outcome::Declined) => "Recusou",
        }
    }

    /// Situações possíveis para o tipo de convocação.
    pub fn allowed_for(kind: EntryKind) -> &'static [Outcome] {
        match kind {
            EntryKind::Promotion => &[Outcome::Pending, Outcome::Enrolled, Outcome::Declined],
            _ => &[Outcome::Pending, Outcome::Enrolled, Outcome::Absent],
        }
    }

    pub fn allowed(self, kind: EntryKind) -> bool {
        Self::allowed_for(kind).contains(&self)
    }

    /// Se a convocação ocupa (ou reserva) uma vaga com esta situação.
    pub fn holds_seat(self) -> bool {
        matches!(self, Outcome::Pending | Outcome::Enrolled)
    }
}

/// Situação atual de uma inscrição, derivada das convocações.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RegistrationStatus {
    /// Nunca convocada.
    Waitlisted,
    /// Convocada e aguardando matrícula.
    Called,
    Enrolled,
    Absent,
}

impl RegistrationStatus {
    pub fn label(self) -> &'static str {
        match self {
            RegistrationStatus::Waitlisted => "Em espera",
            RegistrationStatus::Called => "Convocado(a)",
            RegistrationStatus::Enrolled => "Matriculado(a)",
            RegistrationStatus::Absent => "Faltoso(a)",
        }
    }

    /// Rótulo usado na exportação CSV (mantido igual ao app anterior).
    pub fn export_label(self) -> &'static str {
        match self {
            RegistrationStatus::Waitlisted => "Em espera",
            RegistrationStatus::Called => "Aprovado",
            RegistrationStatus::Enrolled => "Matriculado",
            RegistrationStatus::Absent => "Faltoso",
        }
    }

    pub fn from_outcome(outcome: Option<Outcome>) -> Self {
        match outcome {
            None => RegistrationStatus::Waitlisted,
            Some(Outcome::Pending) => RegistrationStatus::Called,
            Some(Outcome::Enrolled) => RegistrationStatus::Enrolled,
            Some(Outcome::Absent | Outcome::Declined) => RegistrationStatus::Absent,
        }
    }
}

/// Nota guardada em centésimos (655,16 → 65516).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Score(pub i64);

impl Score {
    /// Converte como o app anterior: `valor * 100 + 0.5` em ponto flutuante de
    /// 32 bits, truncado.
    pub fn from_f32(value: f32) -> Self {
        Score((value * 100.0 + 0.5) as i64)
    }
}

impl fmt::Display for Score {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let sign = if self.0 < 0 { "-" } else { "" };
        let abs = self.0.abs();
        write!(f, "{sign}{},{:02}", abs / 100, abs % 100)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Selection {
    pub id: i64,
    pub kind: SelectionKind,
    pub name: String,
    pub year: i32,
    pub institution: String,
    pub degree: String,
}

/// Um curso é a combinação turno × modalidade de concorrência (cota).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Course {
    pub id: i64,
    pub time_slot: TimeSlot,
    pub quota: String,
    /// Total de vagas (sempre par).
    pub seats: i64,
    pub minimum_score: Score,
}

impl Course {
    pub fn seats_per_semester(&self) -> i64 {
        self.seats / 2
    }

    /// Semestre (1 ou 2) de quem tem esta classificação na lista de aprovados:
    /// a primeira metade das vagas vai para o 1º semestre.
    pub fn semester_for_ranking(&self, ranking: i64) -> i64 {
        if ranking <= self.seats_per_semester() {
            1
        } else {
            2
        }
    }

    pub fn title(&self) -> String {
        format!("{} · {}", self.time_slot.label(), self.quota)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Candidate {
    pub id: i64,
    pub cpf: String,
    pub name: String,
    pub social_name: String,
    pub birthdate: String,
    pub sex: String,
    pub mother_name: String,
    pub address_line: String,
    pub address_line2: String,
    pub house_number: String,
    pub neighborhood: String,
    pub municipality: String,
    pub state: String,
    pub cep: String,
    pub email: String,
    pub phone1: String,
    pub phone2: String,
}

/// Onde a inscrição está agora: a convocação mais recente (ignorando convites
/// de adiantamento que não foram aceitos).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Placement {
    pub call_id: i64,
    pub call_number: i64,
    pub kind: EntryKind,
    pub semester: i64,
    pub outcome: Outcome,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Registration {
    pub id: i64,
    pub enrollment_id: String,
    pub option: i64,
    pub languages_score: Score,
    pub humanities_score: Score,
    pub natural_sciences_score: Score,
    pub mathematics_score: Score,
    pub essay_score: Score,
    pub composite_score: Score,
    pub ranking: i64,
    pub selection_kind: SelectionKind,
    pub course: Course,
    pub candidate: Candidate,
    pub placement: Option<Placement>,
}

impl Registration {
    pub fn status(&self) -> RegistrationStatus {
        RegistrationStatus::from_outcome(self.placement.map(|p| p.outcome))
    }

    /// Semestre em que a inscrição ocupa vaga (convocada ou matriculada).
    pub fn semester(&self) -> Option<i64> {
        self.placement
            .filter(|p| p.outcome.holds_seat())
            .map(|p| p.semester)
    }

    /// Nome para exibição: o nome social, quando houver.
    pub fn display_name(&self) -> &str {
        if self.candidate.social_name.trim().is_empty() {
            &self.candidate.name
        } else {
            &self.candidate.social_name
        }
    }
}

/// Ordem das listas de alunos: aprovados antes da lista de espera, porque as
/// classificações das duas listas não se comparam, e dentro de cada uma a
/// ordem de convocação.
pub fn list_order(a: &Registration, b: &Registration) -> std::cmp::Ordering {
    (a.selection_kind == SelectionKind::Waitlist)
        .cmp(&(b.selection_kind == SelectionKind::Waitlist))
        .then(call_order(
            (a.ranking, a.composite_score, a.id),
            (b.ranking, b.composite_score, b.id),
        ))
}

/// Ordem de convocação: melhor classificação primeiro, classificação 0 (sem
/// classificação) por último, empate pela nota (maior primeiro) e depois pelo
/// id da inscrição.
pub fn call_order(a: (i64, Score, i64), b: (i64, Score, i64)) -> std::cmp::Ordering {
    let key = |(ranking, score, id): (i64, Score, i64)| {
        (
            ranking == 0,
            if ranking == 0 { 0 } else { ranking },
            std::cmp::Reverse(score),
            id,
        )
    };
    key(a).cmp(&key(b))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Call {
    pub id: i64,
    pub number: i64,
    pub status: CallStatus,
}

impl Call {
    pub fn title(&self) -> String {
        format!("{}ª chamada", self.number)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CallSemesterSummary {
    pub semester: i64,
    pub initial: i64,
    pub waitlist: i64,
    /// Convites de adiantamento feitos nesta chamada.
    pub promotion: i64,
    /// Convites aceitos.
    pub promotion_accepted: i64,
    pub enrolled: i64,
    pub absent: i64,
    pub pending: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallSummary {
    pub call: Call,
    pub pending: i64,
    pub semesters: Vec<CallSemesterSummary>,
}

/// Uma convocação de uma inscrição numa chamada.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallEntry {
    pub call_id: i64,
    pub call_number: i64,
    pub registration_id: i64,
    pub kind: EntryKind,
    pub semester: i64,
    pub outcome: Outcome,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallEntryDetail {
    pub entry: CallEntry,
    pub registration: Registration,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegistrationDetail {
    pub registration: Registration,
    /// Todas as convocações, da chamada mais antiga para a mais recente.
    pub history: Vec<CallEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemesterInfo {
    pub number: i64,
    /// Número da última chamada quando o semestre foi fechado.
    pub closed_after_call: Option<i64>,
    /// Metade das vagas de todos os cursos.
    pub seats: i64,
    /// Inscrições ocupando vaga (convocadas ou matriculadas) mais convites de
    /// adiantamento pendentes.
    pub occupied: i64,
}

impl SemesterInfo {
    pub fn is_closed(&self) -> bool {
        self.closed_after_call.is_some()
    }

    pub fn vacancies(&self) -> i64 {
        (self.seats - self.occupied).max(0)
    }
}

/// Situação de vagas de um curso em um semestre.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CourseSeats {
    pub course: Course,
    pub semester: i64,
    pub seats: i64,
    pub occupied: i64,
}

impl CourseSeats {
    pub fn vacancies(&self) -> i64 {
        (self.seats - self.occupied).max(0)
    }
}

/// O que a próxima chamada faria, por curso. A mesma estrutura é mostrada na
/// prévia e aplicada ao criar a chamada.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallPlan {
    pub number: i64,
    pub semesters: Vec<SemesterInfo>,
    pub courses: Vec<CoursePlan>,
}

impl CallPlan {
    /// Convocados da lista de espera para o semestre.
    pub fn waitlist(&self, semester: i64) -> usize {
        self.courses.iter().map(|c| c.called(semester).len()).sum()
    }

    /// Convites para alunos do 2º subirem para vagas do 1º.
    pub fn promotions(&self) -> usize {
        self.courses.iter().map(|c| c.promotions.len()).sum()
    }

    /// Todos os que a chamada convoca ou convida.
    pub fn total(&self) -> usize {
        self.promotions() + self.waitlist(1) + self.waitlist(2)
    }

    pub fn vacancies(&self) -> i64 {
        self.courses
            .iter()
            .map(|c| c.vacancies[0] + c.vacancies[1])
            .sum()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoursePlan {
    pub course: Course,
    /// Vagas livres por semestre (0 quando o semestre está fechado).
    pub vacancies: [i64; 2],
    /// Alunos do 2º semestre convidados a subir para vagas do 1º. Vêm antes
    /// da lista de espera.
    pub promotions: Vec<Registration>,
    pub waitlist1: Vec<Registration>,
    pub waitlist2: Vec<Registration>,
}

impl CoursePlan {
    pub fn called(&self, semester: i64) -> &[Registration] {
        if semester == 1 {
            &self.waitlist1
        } else {
            &self.waitlist2
        }
    }
}

/// Vagas do 1º semestre de um curso numa chamada aberta e quem pode subir.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PromotionOptions {
    pub course: Course,
    pub vacancies: i64,
    /// Alunos matriculados no 2º semestre que nunca recusaram subir, na ordem
    /// de classificação (o primeiro é a sugestão).
    pub eligible: Vec<Registration>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn score_display() {
        assert_eq!(Score(65516).to_string(), "655,16");
        assert_eq!(Score(5).to_string(), "0,05");
        assert_eq!(Score(0).to_string(), "0,00");
    }

    #[test]
    fn score_from_float_rounds_like_go() {
        assert_eq!(Score::from_f32(655.17), Score(65517));
        assert_eq!(Score::from_f32(0.0), Score(0));
        assert_eq!(Score::from_f32(712.5), Score(71250));
    }

    #[test]
    fn call_order_puts_unranked_last() {
        use std::cmp::Ordering::*;
        assert_eq!(call_order((1, Score(10), 5), (2, Score(90), 1)), Less);
        assert_eq!(call_order((0, Score(99), 1), (7, Score(1), 2)), Greater);
        assert_eq!(call_order((0, Score(99), 1), (0, Score(50), 2)), Less);
        assert_eq!(call_order((3, Score(50), 9), (3, Score(50), 2)), Greater);
    }

    #[test]
    fn semester_for_ranking() {
        let c = Course {
            id: 1,
            time_slot: TimeSlot::Morning,
            quota: "AC".into(),
            seats: 4,
            minimum_score: Score(0),
        };
        assert_eq!(c.semester_for_ranking(2), 1);
        assert_eq!(c.semester_for_ranking(3), 2);
    }
}
