//! Random statements, on the "Test with random statements" page.
fn main() -> Result<(), Box<dyn std::error::Error>> {
    // The statements are nested deeply, so they need more stack than a thread has by default.
    std::thread::Builder::new()
        .stack_size(64 * 1024 * 1024)
        .spawn(sample)?
        .join()
        .expect("the thread doesn't panic");
    Ok(())
}

/// Stands for the code under test.
fn your_code(sql: &str) {
    let _ = pgtk_sql::document::parse_sql(sql);
}

fn sample() {
    // ANCHOR: sample
    use bumpalo::Bump;
    use pgtk_sql::ast::Statement;
    use pgtk_sql::formatter::format_tokens_sql;
    use recursa::plausible::{Result, Unstructured, UnstructuredExt};
    use recursa::{InArena, PrettyConfig};

    for seed in 0..100_u8 {
        let bytes: Vec<u8> = (0..64_u8)
            .map(|i| i.wrapping_mul(37).wrapping_add(seed.wrapping_mul(91)))
            .collect();
        // The statement lives in the arena.
        let arena = Bump::new();
        let sampled: Result<Statement> =
            Unstructured::new(&bytes).arbitrary_in(&mut InArena::new(&arena, ()));

        // Some byte strings are too short to finish a statement.
        if let Ok(statement) = sampled {
            your_code(&format_tokens_sql(&statement, PrettyConfig::default()));
        }
    }
    // ANCHOR_END: sample
    println!("finished");
}
