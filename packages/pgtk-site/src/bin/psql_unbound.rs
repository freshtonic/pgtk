//! A variable without a value, on the "Render a psql script" page.
fn main() -> Result<(), Box<dyn std::error::Error>> {
    // ANCHOR: sample
    let script = "SELECT * FROM orders WHERE id = :id;";
    let rendered = pgtk_psql::render(script, &pgtk_psql::Variables::new())?;

    println!("{}", rendered.sql());
    for missing in rendered.unbound() {
        println!("no value for {}", missing.name);
    }
    // ANCHOR_END: sample
    Ok(())
}
