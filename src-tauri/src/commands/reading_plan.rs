//! Reading-plan IPC command — optimal book selection from the library catalogue.
//!
//! Fetches the library's books, then solves a 0/1 knapsack (LP/MIP) over the
//! `page_count × rating` value within a fixed reading budget, and returns the
//! optimal selection. Fetched from `maktabati-storage`; computation delegated to
//! `maktabati-reading-plan`.

use maktabati_domain::ReadingStatus;
use maktabati_reading_plan::{optimize, CandidateBook, ReadingPlan, ReadingPlanInput};
use maktabati_storage::repo::book::list;
use tauri::State;

use crate::error::{CmdResult, IntoCmdResult};
use crate::state::AppState;
use maktabati_storage::StorageError;

/// `pages_per_hour × hours_per_week × weeks`, in pages.
/// Compute the optimal reading plan from the library's catalogue.
///
/// The optimiser picks the books that maximise **total `rating`** within the
/// reading budget `pages_per_hour × hours_per_week × weeks` (default 40 pp/h ×
/// 15 h/wk × 2 wks = 1200 pages). Only books with a page count and a status that
/// is not yet finished are eligible.
///
/// # Errors
/// [`AppErrorDto`] when the database cannot be read, or the optimiser fails.
#[specta::specta]
#[tauri::command]
pub async fn reading_plan(state: State<'_, AppState>) -> CmdResult<ReadingPlan> {
    let books = super::blocking(state.db.clone(), |db: &maktabati_storage::Db| {
        list(db)
    })
    .await?;
    let input = ReadingPlanInput {
        books: books
            .into_iter()
            .filter(|b| b.reading_status != ReadingStatus::Finished)
            .filter(|b| b.page_count.map(|p| p > 0).unwrap_or(false))
            .map(|b| CandidateBook {
                id: b.id,
                title: b.title,
                pages: b.page_count.unwrap_or(0) as u32,
                priority: b.rating.unwrap_or(0) as u32,
            })
            .collect(),
        pages_per_hour: 40,
        hours_per_week: 15,
        weeks: 2,
    };
    optimize(&input)
        .map_err(|e| {
            StorageError::Io(std::io::Error::other(e.to_string()))
        })
        .into_cmd()
}
