//! A rendered script, on the pgtk-psql page.
// ANCHOR: script
const SCRIPT: &str = r#"
\set table users
\if :{?id}
SELECT * FROM :"table" WHERE id = :'id';
\else
SELECT * FROM :"table";
\endif
"#;
// ANCHOR_END: script

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // ANCHOR: sample
    let mut variables = pgtk_psql::Variables::new();
    variables.set("id", "42");

    let rendered = pgtk_psql::render(SCRIPT, &variables)?;
    println!("{}", rendered.sql().trim());
    // ANCHOR_END: sample
    Ok(())
}
