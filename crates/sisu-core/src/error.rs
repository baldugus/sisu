//! Erros do domínio. A mensagem (`Display`) é o texto mostrado ao usuário.

use std::path::PathBuf;

pub type Result<T, E = Error> = std::result::Result<T, E>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    // Importação
    #[error("Não é possível importar a lista de aprovados quando já existe uma seleção.")]
    ApprovedSelectionAlreadyExists,
    #[error("Não é possível importar a lista de espera sem a lista de aprovados.")]
    WaitlistRequiresApproved,
    #[error("A lista de espera já foi importada. Exclua-a antes de importar outra.")]
    WaitlistAlreadyExists,
    #[error("Arquivo selecionado não existe.")]
    FileNotFound(PathBuf),
    #[error("Permissão negada para acessar o arquivo.")]
    PermissionDenied(PathBuf),
    #[error("Erro ao abrir o arquivo CSV: {0}")]
    FileOpen(std::io::Error),
    #[error("Arquivo CSV vazio.")]
    FileEmpty,
    #[error("Erro ao analisar o arquivo CSV: {0}")]
    FileParse(String),
    #[error("O arquivo não tem nenhuma inscrição.")]
    NoRegistrationsFound,
    #[error("Linha {line} do arquivo CSV: o campo {field} é inválido ({reason}).")]
    LineMapping {
        line: usize,
        field: &'static str,
        reason: String,
    },
    #[error(
        "Linha {line} do arquivo CSV: o número total de vagas ({count}) deve ser par para divisão entre semestres."
    )]
    OddSeatsCount { line: usize, count: i64 },
    #[error(
        "O curso {time_slot}, {quota} tem {count} aprovados para o {semester}º semestre, mas só {seats} vagas. \
         Confira a classificação (NU_CLASSIFICACAO) no arquivo."
    )]
    TooManyApproved {
        time_slot: &'static str,
        quota: String,
        semester: i64,
        count: i64,
        seats: i64,
    },

    // Seleções
    #[error("Seleção não encontrada.")]
    SelectionNotFound,
    #[error("Não é possível excluir a lista de aprovados enquanto a lista de espera existir.")]
    CannotDeleteApprovedWithWaitlist,
    #[error(
        "Não é possível excluir a seleção depois que a chamada já recebeu matrículas, faltas ou adiantamentos."
    )]
    SelectionHasModifiedEntries,
    #[error("Não é possível excluir a seleção quando existem múltiplas chamadas.")]
    CannotDeleteWithMultipleCalls,
    #[error("Não é possível excluir a seleção quando a primeira chamada está fechada.")]
    CannotDeleteWithClosedFirstCall,
    #[error("Não é possível excluir a lista de espera depois que alguém dela foi convocado.")]
    WaitlistAlreadyCalled,

    // Chamadas
    #[error("Não é possível fechar a chamada com inscrições pendentes.")]
    CallHasPendingEntries,
    #[error("Inscrição não encontrada.")]
    RegistrationNotFound,
    #[error("Convocação não encontrada nesta chamada.")]
    EntryNotFound,
    #[error("A chamada não está aberta.")]
    CallNotOpen,
    #[error("Situação inválida para este tipo de convocação.")]
    InvalidOutcome,
    #[error("Não é possível criar nova chamada enquanto outra está aberta.")]
    OpenCallExists,
    #[error(
        "Não há candidatos para convocar: ninguém do 2º semestre para subir nem na lista de espera para as vagas abertas."
    )]
    NoCandidatesToCall,
    #[error("Os dois semestres estão fechados.")]
    AllSemestersClosed,
    #[error("Importe a lista de aprovados antes.")]
    NoCalls,
    #[error("Chamada não encontrada.")]
    CallNotFound,
    #[error("A primeira chamada só pode ser removida excluindo a lista de aprovados.")]
    CannotDeleteFirstCall,
    #[error("Um semestre foi fechado depois desta chamada. Reabra o semestre antes.")]
    SemesterClosedAfterCall,
    #[error("Todas as vagas de todos os cursos estão ocupadas.")]
    AllCoursesFull,
    #[error("Não é possível reabrir a chamada enquanto existem chamadas posteriores.")]
    CannotReopenCallWithLaterCalls,
    #[error("Não é possível excluir a chamada enquanto existem chamadas posteriores.")]
    CannotDeleteCallWithLaterCalls,
    #[error("Não é possível excluir uma chamada fechada. Reabra-a antes.")]
    CannotDeleteClosedCall,

    // Semestres
    #[error("Semestre inválido.")]
    InvalidSemester,
    #[error("O semestre já está fechado.")]
    SemesterAlreadyClosed,
    #[error("O semestre não está fechado.")]
    SemesterNotClosed,
    #[error(
        "Não é possível reabrir o semestre enquanto existem chamadas criadas depois do fechamento."
    )]
    CannotReopenSemesterWithLaterCalls,
    #[error("Feche a chamada aberta antes de fechar o semestre.")]
    CannotCloseSemesterWithOpenCall,

    // Adiantamento (subir do 2º para o 1º semestre)
    #[error("Não há vaga livre no 1º semestre deste curso.")]
    NoVacancyToPromote,
    #[error("O 1º semestre está fechado.")]
    FirstSemesterClosed,
    #[error(
        "O 2º semestre está fechado: quem subisse deixaria no 2º uma vaga que nenhuma chamada preenche."
    )]
    SecondSemesterClosed,
    #[error(
        "Só alunos matriculados no 2º semestre, que nunca recusaram subir, podem ser convidados."
    )]
    PromotionNotAllowed,
    #[error(
        "A vaga deste candidato já foi ocupada. Desfaça um adiantamento ou outra convocação do curso antes."
    )]
    SeatTaken,
    #[error(
        "Este aluno tem um convite para subir ao 1º semestre nesta chamada. Desfaça o convite antes de mudar a situação no 2º semestre."
    )]
    PromotionInProgress,

    // Banco de dados
    #[error(
        "Este banco de dados foi criado pela versão anterior do SISU (Go) e não pode ser aberto por esta versão. \
         O arquivo não foi alterado."
    )]
    LegacyDatabase(PathBuf),
    #[error("Este banco de dados é de uma versão mais nova do SISU (versão {0}).")]
    NewerDatabase(i64),
    #[error(
        "Este backup é de uma versão mais antiga do SISU (versão {0}) e não pode ser restaurado."
    )]
    OlderBackup(i64),
    #[error("O arquivo não é um backup válido desta versão do SISU.")]
    InvalidBackup,
    #[error("Escolha outro arquivo: este é o próprio banco de dados em uso.")]
    BackupIsDatabase,

    #[error("Erro no banco de dados: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("Erro ao gravar o arquivo: {0}")]
    Io(#[from] std::io::Error),
    #[error("Erro ao gerar o PDF: {0}")]
    Pdf(String),
}
