//! COMMENT ON / SECURITY LABEL ON — share the same `CommentObject`
//! object-kind grammar, so they live in one file. Per §6 Q5 of the
//! destination map, SECURITY LABEL is placed here rather than in a
//! dedicated file because its grammar mirrors COMMENT.

use crate::ast::ddl::aggregate::CreateAggregateArgs;

// --- COMMENT / SECURITY LABEL shared object grammar ---

recursa::ast_node! {
    /// The object kind plus name in a `COMMENT ON` / `SECURITY LABEL ON` clause.
    ///
    /// This models Postgres' `object_type_any_name any_name`,
    /// `object_type_name name`, `COLUMN any_name`, `TYPE/DOMAIN Typename`,
    /// `AGGREGATE/FUNCTION/PROCEDURE/ROUTINE …_with_argtypes`, and the
    /// `CONSTRAINT … ON …` / `POLICY|RULE|TRIGGER … ON …` forms.
    ///
    /// Variant ordering matters: multi-keyword kinds (`MATERIALIZED VIEW`,
    /// `FOREIGN TABLE`, `TEXT SEARCH …`, `ACCESS METHOD`, …) precede any single
    /// keyword that shares their prefix so longest-match-wins picks the most
    /// specific spelling.
    ///
    /// `OPERATOR CLASS` / `OPERATOR FAMILY` precede `OPERATOR`, because `CLASS`
    /// and `FAMILY` are unreserved keywords and can also be the schema of an
    /// operator (`OPERATOR class.+ (int, int)`).
    #[derive(Debug)]
    pub enum CommentObject {
        // CONSTRAINT and object_type_name_on_any_name `name ON any_name` forms —
        // listed first since their leading keyword is unambiguous.
        Constraint(CommentConstraintObject),
        Policy(CommentPolicyObject),
        Rule(CommentRuleObject),
        Trigger(CommentTriggerObject),
        // object_type_any_name `any_name` — multi-word kinds before single-word.
        MaterializedView(CommentMatViewObject),
        ForeignTable(CommentForeignTableObject),
        TextSearchParser(CommentTsParserObject),
        TextSearchDictionary(CommentTsDictionaryObject),
        TextSearchTemplate(CommentTsTemplateObject),
        TextSearchConfiguration(CommentTsConfigObject),
        Table(CommentTableObject),
        Sequence(CommentSequenceObject),
        View(CommentViewObject),
        Index(CommentIndexObject),
        Collation(CommentCollationObject),
        Conversion(CommentConversionObject),
        Statistics(CommentStatisticsObject),
        Column(CommentColumnObject),
        // object_type_name `name` — multi-word kinds before single-word.
        AccessMethod(CommentAccessMethodObject),
        EventTrigger(CommentEventTriggerObject),
        ForeignDataWrapper(CommentForeignDataWrapperObject),
        ProceduralLanguage(CommentProceduralLanguageObject),
        Language(CommentLanguageObject),
        Database(CommentDatabaseObject),
        Role(CommentRoleObject),
        Subscription(CommentSubscriptionObject),
        Tablespace(CommentTablespaceObject),
        Extension(CommentExtensionObject),
        Publication(CommentPublicationObject),
        Schema(CommentSchemaObject),
        Server(CommentServerObject),
        // TYPE/DOMAIN take a Typename.
        Type(CommentTypeObject),
        Domain(CommentDomainObject),
        // Callable objects take a parenthesized argument signature.
        Aggregate(CommentAggregateObject),
        Function(CommentFunctionObject),
        Procedure(CommentProcedureObject),
        Routine(CommentRoutineObject),
        // `OPERATOR {CLASS | FAMILY} any_name USING name` before `OPERATOR op`.
        OperatorClass(CommentOperatorClassObject),
        OperatorFamily(CommentOperatorFamilyObject),
        // `OPERATOR op(args)` — same `operator_with_argtypes` grammar as
        // `DROP OPERATOR`.
        Operator(boxed!(CommentOperatorObject)),
        // `LARGE OBJECT NumericOnly` — gram.y's `COMMENT ON LARGE_P OBJECT_P
        // NumericOnly` arm. Two-keyword lead but disjoint from the other
        // variants once the discriminator (`LARGE`) is reached.
        LargeObject(CommentLargeObjectObject),
        Cast(boxed!(CommentCastObject)),
        Transform(CommentTransformObject),
    }
}

recursa::ast_node! {
    /// `CAST (source AS target)` comment object (gram.y `COMMENT ON CAST '('
    /// Typename AS Typename ')'`).
    #[derive(Debug)]
    #[prefix(CAST)]
    pub struct CommentCastObject {
        #[prefix(LPAREN)]
        #[suffix(RPAREN)]
        pub signature: crate::ast::ddl::cast::CastSignature,
    }
}

recursa::ast_node! {
    /// `TRANSFORM FOR type LANGUAGE name` comment object (gram.y `COMMENT ON
    /// TRANSFORM FOR Typename LANGUAGE name`).
    #[derive(Debug)]
    pub struct CommentTransformObject {
        #[prefix(TRANSFORM FOR)]
        pub type_name: crate::ast::shared::expr::CastType,
        #[prefix(LANGUAGE)]
        pub lang_name: crate::tokens::ColId,
    }
}

recursa::ast_node! {
    /// `OPERATOR CLASS name USING access_method` comment object (gram.y
    /// `COMMENT ON OPERATOR CLASS any_name USING name`).
    #[derive(Debug)]
    pub struct CommentOperatorClassObject {
        #[prefix(OPERATOR CLASS)]
        pub name: crate::ast::shared::names::AnyName,
        #[prefix(USING)]
        pub access_method: crate::tokens::ColId,
    }
}

recursa::ast_node! {
    /// `OPERATOR FAMILY name USING access_method` comment object (gram.y
    /// `COMMENT ON OPERATOR FAMILY any_name USING name`).
    #[derive(Debug)]
    pub struct CommentOperatorFamilyObject {
        #[prefix(OPERATOR FAMILY)]
        pub name: crate::ast::shared::names::AnyName,
        #[prefix(USING)]
        pub access_method: crate::tokens::ColId,
    }
}

recursa::ast_node! {
    /// `LARGE OBJECT NumericOnly` comment object (gram.y `COMMENT ON LARGE_P
    /// OBJECT_P NumericOnly`, REL_17_11 gram.y 7199). An OID above `int32`
    /// lexes as an `FCONST`, so this is `NumericOnly` (issue #88).
    #[derive(Debug)]
    pub struct CommentLargeObjectObject {
        #[prefix(LARGE OBJECT)]
        pub oid: crate::ast::shared::numbers::NumericOnly,
    }
}

recursa::ast_node! {
    /// `OPERATOR op(args)` comment object — Postgres' `operator_with_argtypes`.
    #[derive(Debug)]
    pub struct CommentOperatorObject {
        #[prefix(OPERATOR)]
        pub target: crate::ast::shared::names::OperatorWithArgtypes,
    }
}

recursa::ast_node! {
    /// `TABLE name` comment object.
    #[derive(Debug)]
    pub struct CommentTableObject {
        #[prefix(TABLE)]
        pub name: crate::ast::shared::names::AnyName,
    }
}

recursa::ast_node! {
    /// `SEQUENCE name` comment object.
    #[derive(Debug)]
    pub struct CommentSequenceObject {
        #[prefix(SEQUENCE)]
        pub name: crate::ast::shared::names::AnyName,
    }
}

recursa::ast_node! {
    /// `VIEW name` comment object.
    #[derive(Debug)]
    pub struct CommentViewObject {
        #[prefix(VIEW)]
        pub name: crate::ast::shared::names::AnyName,
    }
}

recursa::ast_node! {
    /// `INDEX name` comment object.
    #[derive(Debug)]
    pub struct CommentIndexObject {
        #[prefix(INDEX)]
        pub name: crate::ast::shared::names::AnyName,
    }
}

recursa::ast_node! {
    /// `COLLATION name` comment object.
    #[derive(Debug)]
    pub struct CommentCollationObject {
        #[prefix(COLLATION)]
        pub name: crate::ast::shared::names::AnyName,
    }
}

recursa::ast_node! {
    /// `CONVERSION name` comment object.
    #[derive(Debug)]
    pub struct CommentConversionObject {
        #[prefix(CONVERSION)]
        pub name: crate::ast::shared::names::AnyName,
    }
}

recursa::ast_node! {
    /// `STATISTICS name` comment object.
    #[derive(Debug)]
    pub struct CommentStatisticsObject {
        #[prefix(STATISTICS)]
        pub name: crate::ast::shared::names::AnyName,
    }
}

recursa::ast_node! {
    /// `COLUMN any_name` comment object.
    #[derive(Debug)]
    pub struct CommentColumnObject {
        #[prefix(COLUMN)]
        pub name: crate::ast::shared::names::AnyColumnName,
    }
}

recursa::ast_node! {
    /// `MATERIALIZED VIEW name` comment object.
    #[derive(Debug)]
    pub struct CommentMatViewObject {
        #[prefix(MATERIALIZED VIEW)]
        pub name: crate::ast::shared::names::AnyName,
    }
}

recursa::ast_node! {
    /// `FOREIGN TABLE name` comment object.
    #[derive(Debug)]
    pub struct CommentForeignTableObject {
        #[prefix(FOREIGN TABLE)]
        pub name: crate::ast::shared::names::AnyName,
    }
}

recursa::ast_node! {
    /// `TEXT SEARCH PARSER name` comment object.
    #[derive(Debug)]
    pub struct CommentTsParserObject {
        #[prefix(TEXT SEARCH PARSER)]
        pub name: crate::ast::shared::names::AnyName,
    }
}

recursa::ast_node! {
    /// `TEXT SEARCH DICTIONARY name` comment object.
    #[derive(Debug)]
    pub struct CommentTsDictionaryObject {
        #[prefix(TEXT SEARCH DICTIONARY)]
        pub name: crate::ast::shared::names::AnyName,
    }
}

recursa::ast_node! {
    /// `TEXT SEARCH TEMPLATE name` comment object.
    #[derive(Debug)]
    pub struct CommentTsTemplateObject {
        #[prefix(TEXT SEARCH TEMPLATE)]
        pub name: crate::ast::shared::names::AnyName,
    }
}

recursa::ast_node! {
    /// `TEXT SEARCH CONFIGURATION name` comment object.
    #[derive(Debug)]
    #[meta(name = "Comment Text Search Configuration Object")]
    pub struct CommentTsConfigObject {
        #[prefix(TEXT SEARCH CONFIGURATION)]
        pub name: crate::ast::shared::names::AnyName,
    }
}

recursa::ast_node! {
    /// `DATABASE name` comment object.
    #[derive(Debug)]
    pub struct CommentDatabaseObject {
        #[prefix(DATABASE)]
        pub name: crate::tokens::ColId,
    }
}

recursa::ast_node! {
    /// `ROLE name` comment object: gram.y `COMMENT ON object_type_name name`,
    /// where `name` is a `ColId` (issue #261).
    #[derive(Debug)]
    pub struct CommentRoleObject {
        #[prefix(ROLE)]
        pub name: crate::tokens::ColId,
    }
}

recursa::ast_node! {
    /// `SUBSCRIPTION name` comment object.
    #[derive(Debug)]
    pub struct CommentSubscriptionObject {
        #[prefix(SUBSCRIPTION)]
        pub name: crate::tokens::ColId,
    }
}

recursa::ast_node! {
    /// `TABLESPACE name` comment object.
    #[derive(Debug)]
    pub struct CommentTablespaceObject {
        #[prefix(TABLESPACE)]
        pub name: crate::tokens::ColId,
    }
}

recursa::ast_node! {
    /// `EXTENSION name` comment object.
    #[derive(Debug)]
    pub struct CommentExtensionObject {
        #[prefix(EXTENSION)]
        pub name: crate::tokens::ColId,
    }
}

recursa::ast_node! {
    /// `PUBLICATION name` comment object.
    #[derive(Debug)]
    pub struct CommentPublicationObject {
        #[prefix(PUBLICATION)]
        pub name: crate::tokens::ColId,
    }
}

recursa::ast_node! {
    /// `SCHEMA name` comment object.
    #[derive(Debug)]
    pub struct CommentSchemaObject {
        #[prefix(SCHEMA)]
        pub name: crate::tokens::ColId,
    }
}

recursa::ast_node! {
    /// `SERVER name` comment object.
    #[derive(Debug)]
    pub struct CommentServerObject {
        #[prefix(SERVER)]
        pub name: crate::tokens::ColId,
    }
}

recursa::ast_node! {
    /// `LANGUAGE name` comment object.
    #[derive(Debug)]
    pub struct CommentLanguageObject {
        #[prefix(LANGUAGE)]
        pub name: crate::tokens::ColId,
    }
}

recursa::ast_node! {
    /// `PROCEDURAL LANGUAGE name` comment object.
    #[derive(Debug)]
    pub struct CommentProceduralLanguageObject {
        #[prefix(PROCEDURAL LANGUAGE)]
        pub name: crate::tokens::ColId,
    }
}

recursa::ast_node! {
    /// `ACCESS METHOD name` comment object.
    #[derive(Debug)]
    pub struct CommentAccessMethodObject {
        #[prefix(ACCESS METHOD)]
        pub name: crate::tokens::ColId,
    }
}

recursa::ast_node! {
    /// `EVENT TRIGGER name` comment object.
    #[derive(Debug)]
    pub struct CommentEventTriggerObject {
        #[prefix(EVENT TRIGGER)]
        pub name: crate::tokens::ColId,
    }
}

recursa::ast_node! {
    /// `FOREIGN DATA WRAPPER name` comment object.
    #[derive(Debug)]
    pub struct CommentForeignDataWrapperObject {
        #[prefix(FOREIGN DATA WRAPPER)]
        pub name: crate::tokens::ColId,
    }
}

recursa::ast_node! {
    /// `TYPE Typename` comment object.
    #[derive(Debug)]
    pub struct CommentTypeObject {
        #[prefix(TYPE)]
        pub type_name: crate::ast::shared::expr::CastType,
    }
}

recursa::ast_node! {
    /// `DOMAIN Typename` comment object.
    #[derive(Debug)]
    pub struct CommentDomainObject {
        #[prefix(DOMAIN)]
        pub type_name: crate::ast::shared::expr::CastType,
    }
}

recursa::ast_node! {
    /// `POLICY name ON table` comment object.
    #[derive(Debug)]
    pub struct CommentPolicyObject {
        #[prefix(POLICY)]
        pub name: crate::tokens::ColId,
        #[prefix(ON)]
        pub table: crate::ast::shared::names::AnyName,
    }
}

recursa::ast_node! {
    /// `RULE name ON table` comment object.
    #[derive(Debug)]
    pub struct CommentRuleObject {
        #[prefix(RULE)]
        pub name: crate::tokens::ColId,
        #[prefix(ON)]
        pub table: crate::ast::shared::names::AnyName,
    }
}

recursa::ast_node! {
    /// `TRIGGER name ON table` comment object.
    #[derive(Debug)]
    pub struct CommentTriggerObject {
        #[prefix(TRIGGER)]
        pub name: crate::tokens::ColId,
        #[prefix(ON)]
        pub table: crate::ast::shared::names::AnyName,
    }
}

recursa::ast_node! {
    /// `CONSTRAINT name ON [DOMAIN] any_name` — the constraint object forms.
    #[derive(Debug)]
    pub struct CommentConstraintObject {
        #[prefix(CONSTRAINT)]
        #[suffix(ON)]
        pub name: crate::tokens::ColId,
        #[presence(DOMAIN)]
        pub domain: bool,
        pub container: crate::ast::shared::names::AnyName,
    }
}

recursa::ast_node! {
    /// `FUNCTION function_with_argtypes` comment object.
    #[derive(Debug)]
    pub struct CommentFunctionObject {
        #[prefix(FUNCTION)]
        pub target: crate::ast::ddl::function::DropFunctionTarget,
    }
}

recursa::ast_node! {
    /// `PROCEDURE function_with_argtypes` comment object.
    #[derive(Debug)]
    pub struct CommentProcedureObject {
        #[prefix(PROCEDURE)]
        pub target: crate::ast::ddl::function::DropFunctionTarget,
    }
}

recursa::ast_node! {
    /// `ROUTINE function_with_argtypes` comment object.
    #[derive(Debug)]
    pub struct CommentRoutineObject {
        #[prefix(ROUTINE)]
        pub target: crate::ast::ddl::function::DropFunctionTarget,
    }
}

recursa::ast_node! {
    /// `AGGREGATE name(args)` — Postgres' `aggregate_with_argtypes`, whose
    /// name is `func_name` and whose signature is `aggr_args`.
    #[derive(Debug)]
    pub struct CommentAggregateObject {
        #[prefix(AGGREGATE)]
        pub name: crate::ast::shared::expr::FuncCallName,
        pub args: CreateAggregateArgs,
    }
}

recursa::ast_node! {
    /// The comment/label text — Postgres' `comment_text` / `security_label`: a
    /// string literal or the keyword `NULL` (drop the comment/label).
    #[derive(Debug)]
    #[meta(docs = "sql-comment: string_literal; sql-comment: NULL")]
    pub enum CommentText {
        #[token(NULL)]
        Null,
        Text(crate::ast::shared::expr::Sconst),
    }
}

// --- COMMENT ---

recursa::ast_node! {
    /// `COMMENT ON object IS { 'text' | NULL }`
    #[derive(Debug)]
    #[meta(description = "Define or change the comment of an object.", docs = "sql-comment")]
    pub struct CommentStmt {
        #[prefix(COMMENT ON)]
        pub object: CommentObject,
        #[prefix(IS)]
        pub text: CommentText,
    }
}

// -----------------------------------------------------------------------
// SECURITY LABEL — same shared object grammar as COMMENT.
// -----------------------------------------------------------------------

// --- SECURITY LABEL ---

recursa::ast_node! {
    /// The object kind plus name in a `SECURITY LABEL ON` clause: gram.y
    /// `SecLabelStmt` (REL_17_11 gram.y 7234-7330). It has the kinds of
    /// [`CommentObject`] except `CONSTRAINT`, `POLICY`, `RULE`, `TRIGGER`,
    /// `OPERATOR`, `OPERATOR CLASS`, `OPERATOR FAMILY`, `CAST` and `TRANSFORM`,
    /// which `SecLabelStmt` does not have (issue #58).
    ///
    /// Variant ordering: as in [`CommentObject`].
    #[derive(Debug)]
    pub enum SecurityLabelObject {
        MaterializedView(CommentMatViewObject),
        ForeignTable(CommentForeignTableObject),
        TextSearchParser(CommentTsParserObject),
        TextSearchDictionary(CommentTsDictionaryObject),
        TextSearchTemplate(CommentTsTemplateObject),
        TextSearchConfiguration(CommentTsConfigObject),
        Table(CommentTableObject),
        Sequence(CommentSequenceObject),
        View(CommentViewObject),
        Index(CommentIndexObject),
        Collation(CommentCollationObject),
        Conversion(CommentConversionObject),
        Statistics(CommentStatisticsObject),
        Column(CommentColumnObject),
        AccessMethod(CommentAccessMethodObject),
        EventTrigger(CommentEventTriggerObject),
        ForeignDataWrapper(CommentForeignDataWrapperObject),
        ProceduralLanguage(CommentProceduralLanguageObject),
        Language(CommentLanguageObject),
        Database(CommentDatabaseObject),
        Role(CommentRoleObject),
        Subscription(CommentSubscriptionObject),
        Tablespace(CommentTablespaceObject),
        Extension(CommentExtensionObject),
        Publication(CommentPublicationObject),
        Schema(CommentSchemaObject),
        Server(CommentServerObject),
        Type(CommentTypeObject),
        Domain(CommentDomainObject),
        Aggregate(CommentAggregateObject),
        Function(CommentFunctionObject),
        Procedure(CommentProcedureObject),
        Routine(CommentRoutineObject),
        LargeObject(CommentLargeObjectObject),
    }
}

recursa::ast_node! {
    /// A security-label provider name — gram.y `opt_provider: FOR
    /// NonReservedWord_or_Sconst` (REL_17_11 gram.y 7347): a string constant,
    /// or a word that is not a reserved keyword.
    #[derive(Debug)]
    pub enum SecurityLabelProviderName {
        String(crate::ast::shared::expr::Sconst),
        Word(crate::tokens::NonReservedWord),
    }
}

recursa::ast_node! {
    /// The `FOR provider` clause on a `SECURITY LABEL` statement — Postgres'
    /// `opt_provider`.
    #[derive(Debug)]
    #[meta(docs = "sql-security-label: provider")]
    pub struct SecurityLabelProvider {
        #[prefix(FOR)]
        pub name: SecurityLabelProviderName,
    }
}

recursa::ast_node! {
    /// `SECURITY LABEL [FOR provider] ON object IS { 'label' | NULL }`
    ///
    /// The object kinds are those of gram.y `SecLabelStmt`
    /// ([`SecurityLabelObject`]).
    #[derive(Debug)]
    #[prefix(SECURITY LABEL)]
    #[meta(description = "Define or change a security label of an object.", docs = "sql-security-label")]
    pub struct SecurityLabelStmt {
        pub provider: Option<SecurityLabelProvider>,
        #[prefix(ON)]
        pub object: SecurityLabelObject,
        #[prefix(IS)]
        pub text: CommentText,
    }
}
