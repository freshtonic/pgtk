//! A formatted statement, on the "Format SQL" page.
fn main() {
    // ANCHOR: sample
    use pgtk_sql::formatter::{FormatStyle, format_sql};

    let sql = "select id, total from orders
        where placed_at > now() - interval '1 day' -- today
        and total > 100 order by total desc";

    let formatted = format_sql(sql, FormatStyle::new(60, 2)).expect("valid SQL");
    println!("{}", formatted.text());
    // ANCHOR_END: sample
}
