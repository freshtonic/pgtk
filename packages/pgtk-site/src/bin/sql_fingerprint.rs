//! Statements that differ only in their constants, on the "Group similar queries" page.
fn main() -> Result<(), Box<dyn std::error::Error>> {
    // ANCHOR: sample
    use pgtk_sql::fingerprint::fingerprint;

    let first = fingerprint("SELECT * FROM users WHERE id IN (1, 2, 3)")?;
    let second = fingerprint("select * from Users where id in ($1)")?;
    let third = fingerprint("SELECT * FROM users WHERE email IN ('a@example.com')")?;

    println!("{}", first == second);
    println!("{}", first == third);
    // ANCHOR_END: sample
    Ok(())
}
