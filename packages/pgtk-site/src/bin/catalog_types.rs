//! What a type is made of, on the "Look things up" page.
fn main() -> Result<(), Box<dyn std::error::Error>> {
    // ANCHOR: sample
    use pgtk_catalog::{QualifiedName, TypeKind};

    let catalog = pgtk_catalog::fixture::pg17();

    for (schema, name) in [
        ("pg_catalog", "_int4"),
        ("information_schema", "sql_identifier"),
        ("pg_catalog", "text"),
    ] {
        let ty = catalog
            .type_named(&QualifiedName::new(schema, name))
            .ok_or("no such type")?;
        match &catalog[ty].kind {
            TypeKind::Array { element } => {
                println!("{name}: an array of {}", catalog[*element].name)
            }
            TypeKind::Domain(domain) => {
                println!("{name}: a domain over {}", catalog[domain.base].name)
            }
            _ => println!("{name}: something else"),
        }
    }
    // ANCHOR_END: sample
    Ok(())
}
