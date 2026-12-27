//! The overloads of a function, on the pgtk-catalog page.
fn main() {
    use pgtk_catalog::SearchPath;

    let catalog = pgtk_catalog::fixture::pg17();
    let path = SearchPath::new(&catalog, ["public"]);
    // ANCHOR: sample
    for function in catalog.functions_visible(&path, "upper") {
        let function = &catalog[function];
        let arguments: Vec<&str> = function
            .arguments
            .iter()
            .map(|argument| catalog[argument.ty].name.as_str())
            .collect();
        println!("{}({})", function.name, arguments.join(", "));
    }
    // ANCHOR_END: sample
}
