# maktabati-reading-plan

Maktabati's **reading-plan optimiser**: choose which books to read so you
maximise your "priority" within a fixed number of pages.

- Mathematical model: **0/1 knapsack** (MILP) — one binary variable per book.
- Solver: **HiGHS** via `good_lp` (no CGo, no extra native deps).
- CLI: `cargo run -p maktabati-reading-plan -- books.json` (or pipe JSON to
  stdin). See `samples/books-late-summer.json` for an example.

## Input

```json
{
  "books": [
    { "id": "b1", "title": "ممالك الظل", "pages": 420, "priority": 9 },
    { "id": "b2", "title": "أصل الأنواع", "pages": 520, "priority": 8 }
  ],
  "pages_per_hour": 40,
  "hours_per_week": 15,
  "weeks": 2
}
```

| Field | Meaning |
| --- | --- |
| `books[].pages` | book length (pages) |
| `books[].priority` | value of finishing it (1–10) |
| `pages_per_hour` | reading speed |
| `hours_per_week × weeks` | your available time |

## Output

```json
{
  "selected": [ { "id": "b1", "title": "ممالك الظل", "pages": 420, "priority": 9 } ],
  "total_pages": 420,
  "total_priority": 9,
  "capacity_pages": 1200,
  "hours_per_week": 15,
  "weeks": 2
}
```

## Library

```rust
let input = ReadingPlanInput { /* ... */ };
let plan = optimize(&input)?; // Result<ReadingPlan, PlanError>
```

## Notes

- The crate opts into the workspace lints, so it forbids `unwrap()` /
  `expect()` and `unsafe`. Return errors explicitly.
- Feels too slow for real paths → pass a finer `pages_per_hour` and more
  `weeks`; the solver is exact, not heuristic.
