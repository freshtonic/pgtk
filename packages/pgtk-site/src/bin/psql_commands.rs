//! The meta-commands of a script, on the "Read meta-commands" page.
fn main() -> Result<(), Box<dyn std::error::Error>> {
    // ANCHOR: sample
    use pgtk_psql::{PsqlItem, Terminator, Variables};

    let script = "\\set name 'Ada Lovelace'\n\\pset null '(null)'\nSELECT 1 \\gset\n";
    let document = pgtk_psql::parse(script)?;

    for item in &document.items {
        let command = match item {
            PsqlItem::Command(command) => command.command(),
            // Commands that send the statement, such as \g and \gset.
            PsqlItem::Terminator(Terminator::Send(command)) => command.command(),
            _ => continue,
        };
        let arguments: Vec<_> = command
            .arguments()
            .iter()
            .map(|argument| argument.value(&Variables::new()))
            .collect();
        println!("{} {arguments:?}", command.name());
    }
    // ANCHOR_END: sample
    Ok(())
}
