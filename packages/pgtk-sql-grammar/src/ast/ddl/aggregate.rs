//! AGGREGATE DDL statements (CREATE/ALTER/DROP).
#![allow(unused_imports)]

use crate::ast::ddl::role::DefList;
use crate::ast::shared::expr::*;
use crate::ast::shared::flags::*;
use crate::ast::shared::names::*;
use crate::ast::shared::numbers::*;
use crate::tokens::{literal, punct};

recursa::ast_node! {
    /// Argument signature of an aggregate in `CREATE`, `ALTER`, `DROP` and
    /// `COMMENT ON AGGREGATE` — Postgres' `aggr_args`:
    ///
    /// ```text
    /// '(' '*' ')'
    ///   | '(' aggr_args_list ')'
    ///   | '(' ORDER BY aggr_args_list ')'
    ///   | '(' aggr_args_list ORDER BY aggr_args_list ')'
    /// ```
    ///
    /// `aggr_arg` is `func_arg` without the output modes ([`AggregateArg`]): a
    /// type, optionally with a mode keyword (`VARIADIC` / `IN`) and an
    /// argument name.
    ///
    /// Variant ordering: `Star` first (the literal `*` is unambiguous), then
    /// `OrderBy` (leading `ORDER BY`), then `BothArgs` (which has an args list
    /// followed by `ORDER BY`), then `Args` (a bare args list). The peek
    /// regex disambiguates `OrderBy` from `BothArgs`/`Args` by the leading
    /// `ORDER` keyword; `BothArgs` and `Args` are disambiguated at parse time
    /// by the presence of a trailing `ORDER BY`.
    ///
    /// `aggr_args` has no default values and no old-style `name = value`
    /// entries, so `ALTER AGGREGATE a(x = 1)` is a syntax error (issue #54).
    #[derive(Debug)]
    pub enum CreateAggregateArgs {
        #[token(LPAREN STAR RPAREN)]
        Star,
        OrderBy(CreateAggregateOrderBy),
        Args(CreateAggregateArgLists),
    }
}

recursa::ast_node! {
    /// gram.y `old_aggr_definition: '(' old_aggr_list ')'`.
    #[derive(Debug)]
    #[prefix(LPAREN)]
    #[suffix(RPAREN)]
    pub struct OldAggregateDefinition {
        #[sep(COMMA)]
        pub elems: one_or_many!(OldAggregateElem),
    }
}

recursa::ast_node! {
    /// gram.y `old_aggr_elem: IDENT '=' def_arg`.
    #[derive(Debug)]
    pub struct OldAggregateElem {
        pub name: crate::tokens::literal::IdentOnly,
        #[prefix(EQ)]
        pub value: crate::ast::ddl::role::DefArg,
    }
}

recursa::ast_node! {
    /// `(ORDER BY aggr_args_list)` — ordered-set aggregate with no plain args.
    #[derive(Debug)]
    #[meta(docs = "xaggr-ordered-set-aggregates")]
    pub struct CreateAggregateOrderBy {
        #[prefix(LPAREN)]
        #[suffix(RPAREN)]
        pub args: CreateAggregateOrderByInner,
    }
}

recursa::ast_node! {
    /// `ORDER BY aggr_args_list` — the `ORDER BY` leads the whole list, so it is
    /// declared on the struct rather than on the repeated field.
    #[derive(Debug)]
    #[prefix(ORDER BY)]
    pub struct CreateAggregateOrderByInner {
        #[sep(COMMA)]
        pub args: one_or_many!(AggregateArg),
    }
}

recursa::ast_node! {
    /// gram.y `aggr_arg: func_arg`. Its action rejects the modes `OUT` and
    /// `INOUT` ("aggregates cannot have output arguments", REL_17_11 gram.y
    /// 8529; REL_14_24 gram.y 7742), so the modes are `IN` and `VARIADIC`
    /// (issue #55).
    #[derive(Debug)]
    #[meta(docs = "sql-createaggregate: arg_data_type")]
    pub enum AggregateArg {
        Input(AggregateInputArg),
        Variadic(AggregateVariadicArg),
    }
}

recursa::ast_node! {
    /// `name IN type`.
    #[derive(Debug)]
    pub struct AggregateInputNameModeArg {
        pub name: crate::tokens::type_function_name,
        #[prefix(IN)]
        pub type_name: crate::ast::ddl::function::FuncArgType,
    }
}

recursa::ast_node! {
    /// `[IN] name type`.
    #[derive(Debug)]
    pub struct AggregateInputNamedArg {
        #[presence(IN)]
        pub explicit_in: bool,
        pub name: crate::tokens::type_function_name,
        pub type_name: crate::ast::ddl::function::FuncArgType,
    }
}

recursa::ast_node! {
    /// `[IN] type`.
    #[derive(Debug)]
    pub struct AggregateInputUnnamedArg {
        #[presence(IN)]
        pub explicit_in: bool,
        pub type_name: crate::ast::ddl::function::FuncArgType,
    }
}

recursa::ast_node! {
    /// An `aggr_arg` that is not `VARIADIC`.
    #[derive(Debug)]
    pub enum AggregateInputArg {
        NameMode(AggregateInputNameModeArg),
        Named(AggregateInputNamedArg),
        Unnamed(AggregateInputUnnamedArg),
    }
}

recursa::ast_node! {
    /// `name VARIADIC type`.
    #[derive(Debug)]
    pub struct AggregateVariadicNameModeArg {
        pub name: crate::tokens::type_function_name,
        #[prefix(VARIADIC)]
        pub type_name: crate::ast::ddl::function::FuncArgType,
    }
}

recursa::ast_node! {
    /// `VARIADIC name type`.
    #[derive(Debug)]
    pub struct AggregateVariadicNamedArg {
        #[prefix(VARIADIC)]
        pub name: crate::tokens::type_function_name,
        pub type_name: crate::ast::ddl::function::FuncArgType,
    }
}

recursa::ast_node! {
    /// `VARIADIC type`.
    #[derive(Debug)]
    pub struct AggregateVariadicUnnamedArg {
        #[prefix(VARIADIC)]
        pub type_name: crate::ast::ddl::function::FuncArgType,
    }
}

recursa::ast_node! {
    /// An `aggr_arg` that is `VARIADIC`.
    #[derive(Debug)]
    pub enum AggregateVariadicArg {
        NameMode(AggregateVariadicNameModeArg),
        Named(AggregateVariadicNamedArg),
        Unnamed(AggregateVariadicUnnamedArg),
    }
}

impl<'input> AggregateVariadicArg<'input> {
    /// The type of the argument.
    pub fn type_name(&self) -> &crate::ast::ddl::function::FuncArgType<'input> {
        match self {
            AggregateVariadicArg::NameMode(arg) => &arg.type_name,
            AggregateVariadicArg::Named(arg) => &arg.type_name,
            AggregateVariadicArg::Unnamed(arg) => &arg.type_name,
        }
    }

    /// The type of the argument, to change it.
    pub fn type_name_mut(&mut self) -> &mut crate::ast::ddl::function::FuncArgType<'input> {
        match self {
            AggregateVariadicArg::NameMode(arg) => &mut arg.type_name,
            AggregateVariadicArg::Named(arg) => &mut arg.type_name,
            AggregateVariadicArg::Unnamed(arg) => &mut arg.type_name,
        }
    }
}

recursa::ast_node! {
    /// The direct arguments of an ordered-set aggregate, when the last one is
    /// not `VARIADIC`.
    #[derive(Debug)]
    pub enum InputDirectArgs {
        /// One direct argument.
        Only(AggregateInputArg),
        /// The arguments before the last one, and the last one.
        After(
            #[sep(COMMA)] one_or_many!(AggregateArg),
            #[prefix(COMMA)] AggregateInputArg,
        ),
    }
}

recursa::ast_node! {
    /// The direct arguments of an ordered-set aggregate, when the last one is
    /// `VARIADIC`.
    #[derive(Debug)]
    pub enum VariadicDirectArgs {
        /// One direct argument.
        Only(AggregateVariadicArg),
        /// The arguments before the last one, and the last one.
        After(
            #[sep(COMMA)] one_or_many!(AggregateArg),
            #[prefix(COMMA)] AggregateVariadicArg,
        ),
    }
}

recursa::ast_node! {
    /// `ORDER BY VARIADIC type`: the only aggregated argument that can follow a
    /// `VARIADIC` direct argument.
    #[derive(Debug)]
    #[prefix(ORDER BY)]
    pub struct VariadicOrderedTail {
        pub arg: AggregateVariadicArg,
    }
}

recursa::ast_node! {
    /// The aggregated arguments that can't follow a `VARIADIC` direct argument.
    #[derive(Debug)]
    pub enum OtherOrderedTail {
        #[prefix(ORDER BY)]
        Input(AggregateInputArg, #[prefix_each(COMMA)] zero_or_many!(AggregateArg)),
        #[prefix(ORDER BY)]
        Several(AggregateVariadicArg, #[prefix_each(COMMA)] one_or_many!(AggregateArg)),
    }
}

recursa::ast_node! {
    /// `(..., VARIADIC type ORDER BY VARIADIC type)`. The two types are the
    /// same.
    #[derive(Debug)]
    #[prefix(LPAREN)]
    #[suffix(RPAREN)]
    #[validate(crate::ast::validation::ordered_set_arguments)]
    pub struct VariadicOrderedArgs {
        pub direct: VariadicDirectArgs,
        pub ordered: VariadicOrderedTail,
    }
}

/// Samples the arguments with one type in both places: reading the same bytes
/// twice gives the same type.
#[cfg(feature = "plausible")]
pub fn sample_variadic_ordered_args<'a, 'arena, C>(
    input: &mut recursa::plausible::Unstructured<'a>,
    cx: &mut recursa::InArena<'arena, C>,
) -> recursa::plausible::Result<recursa::ArenaBox<'arena, VariadicOrderedArgs<'arena>>> {
    use recursa::plausible::{Unstructured, UnstructuredExt};

    /// The bytes that one type gets.
    const TYPE_ENTROPY: usize = 32;

    // Sample the two parts, not the whole Node: the sampler of the Node runs
    // `ordered_set_arguments`, which refuses two types that are not the same.
    let mut direct: VariadicDirectArgs<'arena> = input.arbitrary_in(cx)?;
    let mut ordered: VariadicOrderedTail<'arena> = input.arbitrary_in(cx)?;
    let bytes = input.bytes(TYPE_ENTROPY.min(input.len()))?;
    let (VariadicDirectArgs::Only(last) | VariadicDirectArgs::After(_, last)) = &mut direct;
    *last.type_name_mut() = Unstructured::new(bytes).arbitrary_in(cx)?;
    *ordered.arg.type_name_mut() = Unstructured::new(bytes).arbitrary_in(cx)?;
    Ok(recursa::ArenaBox::new_in(
        VariadicOrderedArgs { direct, ordered },
        cx.arena,
    ))
}

recursa::ast_node! {
    /// `(aggr_args_list [ORDER BY aggr_args_list])`.
    ///
    /// gram.y `makeOrderedSetArgs`: when the last direct argument is
    /// `VARIADIC`, one `VARIADIC` argument of the same type must follow
    /// `ORDER BY`.
    #[derive(Debug)]
    #[refused(
        syntax(
            #[prefix(LPAREN)]
            VariadicDirectArgs,
            #[suffix(RPAREN)]
            OtherOrderedTail,
        ),
        code = "0A000",
        message = "an ordered-set aggregate with a VARIADIC direct argument must have one VARIADIC aggregated argument of the same data type",
        cite = "gram.y REL_17_11 18843, makeOrderedSetArgs",
        at = 1,
    )]
    pub enum CreateAggregateArgLists {
        /// No `ORDER BY`.
        #[prefix(LPAREN)]
        #[suffix(RPAREN)]
        Plain(#[sep(COMMA)] one_or_many!(AggregateArg)),
        /// The last direct argument is not `VARIADIC`.
        #[prefix(LPAREN)]
        #[suffix(RPAREN)]
        Ordered(boxed!(InputDirectArgs), CreateAggregateOrderedTail),
        /// The last direct argument is `VARIADIC`.
        Variadic(
            #[cfg_attr(
                feature = "plausible",
                plausible(with = crate::ast::ddl::aggregate::sample_variadic_ordered_args)
            )]
            boxed!(VariadicOrderedArgs),
        ),
    }
}

recursa::ast_node! {
    /// `ORDER BY aggr_args_list` tail of an ordered-set aggregate signature.
    ///
    /// `ORDER BY` leads the whole list, so it is declared on the struct.
    #[derive(Debug)]
    #[prefix(ORDER BY)]
    pub struct CreateAggregateOrderedTail {
        #[sep(COMMA)]
        pub ordered: one_or_many!(AggregateArg),
    }
}

recursa::ast_node! {
    /// `CREATE [OR REPLACE] AGGREGATE func_name { aggr_args definition |
    /// old_aggr_definition }` — gram.y `DefineStmt` (REL_17_11 gram.y
    /// 6235-6256).
    #[derive(Debug)]
    pub struct AggregateSig {
        /// gram.y `DefineStmt: CREATE … AGGREGATE func_name …`.
        pub name: crate::ast::shared::expr::FuncCallName,
        pub form: AggregateForm,
    }
}

recursa::ast_node! {
    /// The two forms of `CREATE AGGREGATE` after the name.
    ///
    /// The old form is one `(name = value, ...)` group. The modern form is
    /// the argument signature and then the definition list. The old group
    /// takes no definition list after it, and the modern signature takes no
    /// `name = value` entry, because an `aggr_arg` has no default (issue
    /// #54).
    ///
    /// Variant ordering: both open with `(`; `name =` decides for `Old`.
    #[derive(Debug)]
    pub enum AggregateForm {
        /// gram.y `old_aggr_definition`.
        Old(OldAggregateDefinition),
        /// gram.y `aggr_args definition`.
        Modern(ModernAggregateDefinition),
    }
}

recursa::ast_node! {
    /// gram.y `aggr_args definition`: the modern `CREATE AGGREGATE` form.
    #[derive(Debug)]
    pub struct ModernAggregateDefinition {
        pub args: CreateAggregateArgs,
        pub definition: DefList,
    }
}

recursa::ast_node! {
    #[derive(Debug)]
    #[meta(description = "Define a new aggregate function.", docs = "sql-createaggregate")]
    pub struct CreateAggregateStmt {
        #[prefix(CREATE)]
        #[suffix(AGGREGATE)]
        #[presence(OR REPLACE)]
        pub or_replace: bool,
        pub signature: AggregateSig,
    }
}

recursa::ast_node! {
    /// A single `DROP AGGREGATE` target: a qualified name plus its `(...)`
    /// argument signature — Postgres' `aggregate_with_argtypes`.
    #[derive(Debug)]
    pub struct DropAggregateTarget {
        /// gram.y `aggregate_with_argtypes: func_name aggr_args`.
        pub name: crate::ast::shared::expr::FuncCallName,
        pub args: CreateAggregateArgs,
    }
}

recursa::ast_node! {
    /// `DROP AGGREGATE [IF EXISTS] name(args) [, ...] [CASCADE | RESTRICT]`.
    #[derive(Debug)]
    #[prefix(DROP AGGREGATE)]
    #[meta(description = "Remove an aggregate function.", docs = "sql-dropaggregate")]
    pub struct DropAggregateStmt {
        pub if_exists: Option<IfExists>,
        #[sep(COMMA)]
        pub targets: one_or_many!(DropAggregateTarget),
        pub behavior: Option<DropBehavior>,
    }
}

recursa::ast_node! {
    /// One action on `ALTER AGGREGATE name(args) action` — Postgres'
    /// `RenameStmt`, `AlterOwnerStmt`, and `AlterObjectSchemaStmt` branches
    /// for aggregates. Aggregates have no `[NO] DEPENDS ON EXTENSION` and no
    /// `alterfunc_opt_list` form in gram.y.
    ///
    /// Variant ordering: each variant has a distinct leading keyword
    /// (`RENAME`, `OWNER`, `SET`), so order is for clarity only.
    #[derive(Debug)]
    pub enum AlterAggregateAction {
        Rename(RenameTo),
        Owner(OwnerTo),
        SetSchema(SetSchemaClause),
    }
}

recursa::ast_node! {
    /// `ALTER AGGREGATE aggregate_with_argtypes { RENAME TO new | OWNER TO
    /// role | SET SCHEMA new }` — Postgres' `RenameStmt`, `AlterOwnerStmt`,
    /// and `AlterObjectSchemaStmt` branches for aggregates.
    ///
    /// The argument signature uses Postgres' full `aggr_args` shape (covers
    /// `(*)`, plain type lists, and the ordered-set `(... ORDER BY ...)`
    /// forms) — reuses [`CreateAggregateArgs`] from the CREATE AGGREGATE
    /// path.
    #[derive(Debug)]
    #[meta(description = "Change the definition of an aggregate function.", docs = "sql-alteraggregate")]
    pub struct AlterAggregateStmt {
        /// gram.y `aggregate_with_argtypes: func_name aggr_args`.
        #[prefix(ALTER AGGREGATE)]
        pub name: crate::ast::shared::expr::FuncCallName,
        pub args: CreateAggregateArgs,
        pub action: AlterAggregateAction,
    }
}
