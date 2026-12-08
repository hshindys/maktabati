//! maktabati-reading-plan — optimal reading-plan optimiser.
//!
//! Solves a 0/1 knapsack (MILP) over a reading budget:
//! `pages_per_hour × hours_per_week × weeks` total pages, maximising the
//! sum of selected books' priorities.
//!
//! The CLI lives in `src/bin/plan.rs`; the library entry point is [`optimize`].
//!
//! # Example
//! ```
//! use maktabati_reading_plan::{optimize, CandidateBook, ReadingPlanInput};
//!
//! let input = ReadingPlanInput {
//!     books: vec![CandidateBook {
//!         id: "a".into(),
//!         title: "ممالك الظل".into(),
//!         pages: 420,
//!         priority: 9,
//!     }],
//!     pages_per_hour: 40,
//!     hours_per_week: 15,
//!     weeks: 2,
//! };
//! let plan = optimize(&input).expect("a feasible plan");
//! assert_eq!(plan.selected.len(), 1);
//! ```

use good_lp::{default_solver, variable, variables, Expression, Solution, SolverModel};
use serde::{Deserialize, Serialize};
use specta::Type;
use thiserror::Error;

/// A candidate book.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct CandidateBook {
    pub id: String,
    pub title: String,
    pub pages: u32,
    pub priority: u32,
}

/// Input to the planner.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct ReadingPlanInput {
    pub books: Vec<CandidateBook>,
    pub pages_per_hour: u32,
    pub hours_per_week: u32,
    pub weeks: u32,
}

/// The result of an optimisation run.
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
pub struct ReadingPlan {
    pub selected: Vec<CandidateBook>,
    pub total_pages: u32,
    pub total_priority: u32,
    pub capacity_pages: u32,
    pub hours_per_week: u32,
    pub weeks: u32,
}

#[derive(Debug, Error, PartialEq, Eq, Type)]
pub enum PlanError {
    #[error("no books supplied")]
    Empty,
    #[error("solver failed: {0}")]
    Solver(String),
    #[error("no feasible plan")]
    Infeasible,
}

/// Optimise which books to read within the available time.
pub fn optimize(input: &ReadingPlanInput) -> Result<ReadingPlan, PlanError> {
    if input.books.is_empty() {
        return Err(PlanError::Empty);
    }
    let capacity = input
        .pages_per_hour
        .checked_mul(input.hours_per_week)
        .and_then(|h| h.checked_mul(input.weeks))
        .unwrap_or(0);

    // Columns: one binary variable per book (0 = not read, 1 = read).
    let mut v = variables!();
    let picked: Vec<_> = input
        .books
        .iter()
        .map(|b| v.add(variable().integer().min(0).max(1).name(b.id.clone())))
        .collect();

    // Objective: maximise total priority (value) of the selection.
    let mut obj = Expression::default();
    for (book, var) in input.books.iter().zip(&picked) {
        obj += book.priority as f64 * *var;
    }

    // Constraint: total pages ≤ capacity.
    let mut pages = Expression::default();
    for (book, var) in input.books.iter().zip(&picked) {
        pages += book.pages as f64 * *var;
    }

    let sol = v
        .maximise(obj)
        .using(default_solver)
        .with(pages.leq(capacity as f64))
        .solve()
        .map_err(|e| PlanError::Solver(e.to_string()))?;

    let mut selected = Vec::new();
    let mut total_pages = 0u32;
    let mut total_priority = 0u32;
    for (book, var) in input.books.iter().zip(&picked) {
        if sol.value(*var) > 0.5 {
            selected.push(book.clone());
            total_pages += book.pages;
            total_priority += book.priority;
        }
    }

    if selected.is_empty() {
        return Err(PlanError::Infeasible);
    }

    Ok(ReadingPlan {
        selected,
        total_pages,
        total_priority,
        capacity_pages: capacity,
        hours_per_week: input.hours_per_week,
        weeks: input.weeks,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// With a 100-page budget, the 100-page book (priority 10) beats the
    /// 500-page book (priority 1) — the 0/1 knapsack property.
    #[test]
    fn picks_highest_value_books_within_budget() {
        let input = ReadingPlanInput {
            books: vec![
                CandidateBook {
                    id: "a".into(),
                    title: "أ".into(),
                    pages: 100,
                    priority: 10,
                },
                CandidateBook {
                    id: "b".into(),
                    title: "ب".into(),
                    pages: 500,
                    priority: 1,
                },
            ],
            pages_per_hour: 10,
            hours_per_week: 10,
            weeks: 1,
        };
        let plan = match optimize(&input) {
            Ok(p) => p,
            Err(PlanError::Infeasible) => panic!("unexpected infeasibility"),
            Err(e) => panic!("unexpected error: {e}"),
        };
        assert_eq!(plan.selected.len(), 1);
        assert_eq!(plan.selected[0].id, "a");
        assert_eq!(plan.total_pages, 100);
        assert_eq!(plan.total_priority, 10);
    }

    #[test]
    fn returns_empty_when_no_books() {
        let input = ReadingPlanInput {
            books: vec![],
            pages_per_hour: 40,
            hours_per_week: 15,
            weeks: 2,
        };
        let err = match optimize(&input) {
            Ok(p) => panic!("expected an error, got {p:?}"),
            Err(e) => e,
        };
        assert_eq!(err, PlanError::Empty);
    }
}
