//! Knowledge model for entities, claims and evidence.

mod entity;
mod evidence;
mod extractor;
mod fact;
mod locator;
mod standing;
pub use entity::*;
pub use evidence::*;
pub use extractor::*;
pub use fact::*;
pub use locator::*;
pub use standing::*;

#[cfg(test)]
mod tests;

#[cfg(unix)]
mod validation;
#[cfg(unix)]
pub use validation::*;

#[cfg(test)]
mod evidence_tests;
