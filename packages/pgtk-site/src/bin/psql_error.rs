//! An error in rendered SQL, traced back to the script, on the pgtk-psql page.
use pgtk_psql::Origin;
use pgtk_sql::document::SqlParseError;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // ANCHOR: sample
    let script = "\\set columns 'id, name,'\nSELECT :columns FROM users;";
    let rendered = pgtk_psql::render(script, &pgtk_psql::Variables::new())?;
    println!("{}", rendered.sql().trim());

    if let Err(SqlParseError::Rejected(rejection)) = rendered.parse_sql() {
        let error = rejection.postgres();
        println!("{}", error.message());

        let origin = rendered.map().origin(error.location().unwrap());
        if let Origin::Verbatim(offset) = origin {
            let line = script[..offset].lines().count();
            println!("line {line} of the script, before `{}`", &script[offset..]);
        }
    }
    // ANCHOR_END: sample
    Ok(())
}
