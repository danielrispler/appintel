//! Knowledge model for entities, claims and evidence.

mod fact;
mod locator;
mod standing;
pub use fact::*;
pub use locator::*;
pub use standing::*;

#[cfg(test)]
mod tests;

#[cfg(unix)]
mod validation;
#[cfg(unix)]
pub use validation::*;
