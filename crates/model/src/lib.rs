//! Knowledge model for entities, claims and evidence.

mod fact;
mod locator;
pub use fact::*;
pub use locator::*;

#[cfg(test)]
mod tests;

#[cfg(unix)]
mod validation;
#[cfg(unix)]
pub use validation::*;
