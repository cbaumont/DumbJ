pub mod corpus;
pub mod scenarios;

use thiserror::Error;

#[derive(Debug, Error)]
pub enum BenchError {
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Syntax(#[from] dumbj_syntax::SyntaxError),
    #[error(transparent)]
    Text(#[from] dumbj_text::TextError),
    #[error("the work stopped before it finished")]
    Cancelled,
}
