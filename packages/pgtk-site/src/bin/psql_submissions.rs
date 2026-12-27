//! What psql would send, on the "Render a psql script" page.
fn main() -> Result<(), Box<dyn std::error::Error>> {
    // ANCHOR: sample
    let script = "SELECT 1; SELECT 2\\; SELECT 3;\nSELECT 4 \\g\n";
    let rendered = pgtk_psql::render(script, &pgtk_psql::Variables::new())?;

    for submission in rendered.submissions() {
        println!("{:?}", &rendered.sql()[submission.rendered]);
    }
    // ANCHOR_END: sample
    Ok(())
}
