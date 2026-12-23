pub mod joints;
pub mod layout;
#[cfg(target_arch = "wasm32")]
pub mod page;
pub mod small;
pub mod solver;
#[cfg(test)]
mod tests;

pub use solver::Solver;
