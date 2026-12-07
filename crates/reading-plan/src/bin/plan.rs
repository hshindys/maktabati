//! Command-line demo for `maktabati-reading-plan`.
//!
//! Usage:
//!   cargo run -p maktabati-reading-plan -- books.json
//!   cat books.json | cargo run -p maktabati-reading-plan --   # stdin

use maktabati_reading_plan::{optimize, ReadingPlan, ReadingPlanInput};
use std::env;
use std::fs;
use std::io::{self, Read};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = env::args().collect();
    let src = if args.len() > 1 {
        Some(args[1].clone())
    } else {
        None
    };
    let input = load(&src)?;
    let plan = optimize(&input)?;
    print_plan(&plan);
    Ok(())
}

fn load(src: &Option<String>) -> Result<ReadingPlanInput, Box<dyn std::error::Error>> {
    let text = match src {
        Some(path) => fs::read_to_string(path)?,
        None => {
            let mut buf = Vec::new();
            io::stdin().lock().read_to_end(&mut buf)?;
            String::from_utf8(buf)?
        }
    };
    let input: ReadingPlanInput = serde_json::from_str(&text)?;
    if input.books.is_empty() {
        eprintln!("warning: no books supplied, nothing to optimise");
    }
    Ok(input)
}

fn print_plan(plan: &ReadingPlan) {
    println!("مخطط القراءة — Maktabati Reading Plan");
    println!("{:-<60}", "");
    println!(
        "المتاح            : {} صفحة ( {} ساعة/أسبوع × {} أسبوع )",
        plan.capacity_pages, plan.hours_per_week, plan.weeks
    );
    println!("{:-<60}", "");
    for b in &plan.selected {
        println!("  ✔ {} ({} صفحة, أهمية {})", b.title, b.pages, b.priority);
    }
    println!("{:-<60}", "");
    println!(
        "إجمالي الصفحات    : {} / {} ({:.0}% مستخدم)",
        plan.total_pages,
        plan.capacity_pages,
        plan.total_pages as f64 / plan.capacity_pages as f64 * 100.0
    );
    println!("إجمالي الأهمية     : {}", plan.total_priority);
}
