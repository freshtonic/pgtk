//! Plain names for AST nodes and tokens.

/// Returns the words of a type name in title case: `UnicodeStringLit` gives
/// `Unicode String Literal`.
pub fn plain_name(ident: &str) -> String {
    split_words(ident)
        .iter()
        .map(|word| expand(word))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Returns a name as a file name without its extension: `CREATE TABLE Statement` gives
/// `create-table-statement`.
pub fn slug(name: &str) -> String {
    name.split(|scalar: char| !scalar.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join("-")
        .to_ascii_lowercase()
}

/// Splits `TSConfigAddMapping` into `TS`, `Config`, `Add` and `Mapping`.
fn split_words(ident: &str) -> Vec<&str> {
    let bytes = ident.as_bytes();
    let mut words = Vec::new();
    let mut start = 0;
    for index in 1..bytes.len() {
        let upper = bytes[index].is_ascii_uppercase();
        let after_lower = !bytes[index - 1].is_ascii_uppercase();
        let before_lower = bytes
            .get(index + 1)
            .is_some_and(|next| next.is_ascii_lowercase());
        if upper && (after_lower || before_lower) {
            words.push(&ident[start..index]);
            start = index;
        }
    }
    words.push(&ident[start..]);
    words
}

/// Writes one word of a type name in full.
fn expand(word: &str) -> &str {
    match word {
        "Agg" => "Aggregate",
        "Arg" => "Argument",
        "Args" => "Arguments",
        "Argtypes" => "Argument Types",
        "Attr" => "Attribute",
        "Attrs" => "Attributes",
        "Bool" => "Boolean",
        "Cmd" => "Command",
        "Cmds" => "Commands",
        "Cmp" => "Comparison",
        "Col" => "Column",
        "Coll" => "Collation",
        "Cols" => "Columns",
        "Config" => "Configuration",
        "Const" => "Constant",
        "Constr" => "Constraint",
        "Ctas" => "CREATE TABLE AS",
        "Cte" => "CTE",
        "Db" => "Database",
        "Def" => "Definition",
        "Dicts" => "Dictionaries",
        "Dir" => "Direction",
        "El" => "Element",
        "Elem" => "Element",
        "Elems" => "Elements",
        "Expr" => "Expression",
        "Exprs" => "Expressions",
        "Fdw" => "Foreign-Data Wrapper",
        "Func" => "Function",
        "Id" | "Ident" => "Identifier",
        "Json" => "JSON",
        "Kw" => "Keyword",
        "Lit" => "Literal",
        "Mat" => "Materialized",
        "Mul" => "Multiplication",
        "Num" => "Number",
        "Obj" => "Object",
        "Oids" => "OIDs",
        "Op" => "Operator",
        "Opclass" => "Operator Class",
        "Opt" => "Option",
        "Opts" => "Options",
        "Param" => "Parameter",
        "Params" => "Parameters",
        "Paren" => "Parenthesized",
        "Parens" => "Parentheses",
        "Pct" => "Percent",
        "Pow" => "Power",
        "Prec" => "Precedence",
        "Priv" => "Privilege",
        "Privs" => "Privileges",
        "Qual" => "Qualifier",
        "Ref" => "Reference",
        "Rel" => "Relation",
        "Reloptions" => "Storage Parameters",
        "Sconst" => "String Constant",
        "Sep" => "Separator",
        "Seq" => "Sequence",
        "Seqs" => "Sequences",
        "Setof" => "SETOF",
        "Sig" => "Signature",
        "Spec" => "Specification",
        "Sql" => "SQL",
        "Stats" => "Statistics",
        "Stmt" => "Statement",
        "TS" | "Ts" => "Text Search",
        "Uescape" => "UESCAPE",
        "Xml" => "XML",
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn type_names_become_plain_names() {
        assert_eq!(plain_name("UnicodeStringLit"), "Unicode String Literal");
        assert_eq!(
            plain_name("TSConfigAddMapping"),
            "Text Search Configuration Add Mapping"
        );
        assert_eq!(plain_name("Statement"), "Statement");
    }

    #[test]
    fn slugs_hold_only_letters_digits_and_hyphens() {
        assert_eq!(
            slug("Foreign-Data Wrapper (ALTER)"),
            "foreign-data-wrapper-alter"
        );
    }
}
