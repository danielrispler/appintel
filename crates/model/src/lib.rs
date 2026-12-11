//! Knowledge model for entities, claims and evidence.

mod condition;
mod entity;
mod evidence;
mod extractor;
mod fact;
mod lint;
mod locator;
mod result;
mod standing;
pub use condition::*;
pub use entity::*;
pub use evidence::*;
pub use extractor::*;
pub use fact::*;
pub use lint::*;
pub use locator::*;
pub use result::*;
pub use standing::*;

#[cfg(test)]
mod result_tests;
#[cfg(test)]
mod tests;

#[cfg(unix)]
mod validation;
#[cfg(unix)]
pub use validation::*;

#[cfg(test)]
mod evidence_tests;
