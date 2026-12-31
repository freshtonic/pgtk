//! The derive macro of [`plausible`](https://docs.rs/plausible). Use it through that crate.

use proc_macro2::{Span, TokenStream};
use quote::{ToTokens, quote};
use std::collections::BTreeSet;
use syn::parse::{Parse, ParseStream};
use syn::punctuated::Punctuated;
use syn::visit_mut::{self, VisitMut};
use syn::{
    Attribute, Data, DeriveInput, Error, Expr, Fields, Generics, Ident, Lifetime, LifetimeParam,
    LitStr, Result, Token, Type, WherePredicate, parse_macro_input, parse_quote,
};

/// Derives `Plausible`.
///
/// Fields are generated in the order that you declare them, so a field can depend on what an
/// earlier field wrote to the context.
///
/// # On the type
///
/// - `#[plausible(context = Type)]`: the context. Without it, the type works in every context,
///   and so must each of its fields. The context can use lifetimes that the type does not have,
///   and it can leave them out: `context = Scope<'_>`.
/// - `#[plausible(bound = "T: MyBound")]`: replaces the bound `T: Plausible<...>` that the
///   derive puts on each type parameter. `bound = ""` gives no bounds.
///
/// # On a variant
///
/// - `#[plausible(when = condition)]`: offers the variant only when the condition, a
///   `Fn(&Context) -> bool`, is true.
/// - `#[plausible(skip)]`: never generates the variant.
///
/// If no variant is possible, the result is `Error::IncorrectFormat`.
///
/// # On a field
///
/// - `#[plausible(with = function)]`: calls a function or a closure,
///   `FnOnce(&mut Unstructured, &mut Context) -> Result<Field>`.
/// - `#[plausible(plain)]`: uses the `Arbitrary` impl of the field, without the context.
/// - `#[plausible(default)]`: uses `Default::default()`.
/// - `#[plausible(value = expression)]`: uses that value.
#[proc_macro_derive(Plausible, attributes(plausible))]
pub fn derive_plausible(input: proc_macro::TokenStream) -> proc_macro::TokenStream {
    expand(parse_macro_input!(input as DeriveInput))
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

/// One option of an `#[plausible(...)]` attribute.
enum Opt {
    Context(Type),
    Bound(Vec<WherePredicate>),
    When(Expr),
    Skip,
    With(Expr),
    Plain,
    Default,
    Value(Expr),
}

impl Parse for Opt {
    fn parse(input: ParseStream) -> Result<Self> {
        let name = input.call(<Ident as syn::ext::IdentExt>::parse_any)?;
        let value = || input.parse::<Token![=]>();
        Ok(match name.to_string().as_str() {
            "context" => value().and_then(|_| input.parse().map(Opt::Context))?,
            "bound" => {
                value()?;
                let text: LitStr = input.parse()?;
                let parser = Punctuated::<WherePredicate, Token![,]>::parse_terminated;
                Opt::Bound(text.parse_with(parser)?.into_iter().collect())
            }
            "when" => value().and_then(|_| input.parse().map(Opt::When))?,
            "with" => value().and_then(|_| input.parse().map(Opt::With))?,
            "value" => value().and_then(|_| input.parse().map(Opt::Value))?,
            "skip" => Opt::Skip,
            "plain" => Opt::Plain,
            "default" => Opt::Default,
            other => {
                return Err(Error::new(name.span(), format!("unknown option `{other}`")));
            }
        })
    }
}

/// The options of an item, each with the place to report an error.
fn options(attrs: &[Attribute]) -> Result<Vec<(Span, Opt)>> {
    let mut all = Vec::new();
    for attr in attrs.iter().filter(|a| a.path().is_ident("plausible")) {
        attr.parse_args_with(|input: ParseStream| {
            while !input.is_empty() {
                all.push((input.span(), input.parse()?));
                if !input.is_empty() {
                    input.parse::<Token![,]>()?;
                }
            }
            Ok(())
        })?;
    }
    Ok(all)
}

/// Sets an option once.
fn set<T>(slot: &mut Option<T>, value: T, at: Span) -> Result<()> {
    match slot.replace(value) {
        None => Ok(()),
        Some(_) => Err(Error::new(at, "this conflicts with an earlier option")),
    }
}

/// Gives a name to each lifetime that the context leaves out, and collects the names.
struct Lifetimes {
    used: BTreeSet<Lifetime>,
    elided: usize,
}

impl Lifetimes {
    fn fresh(&mut self) -> Lifetime {
        self.elided += 1;
        Lifetime::new(&format!("'__cx{}", self.elided), Span::call_site())
    }
}

impl VisitMut for Lifetimes {
    fn visit_type_reference_mut(&mut self, node: &mut syn::TypeReference) {
        if node.lifetime.is_none() {
            node.lifetime = Some(self.fresh());
        }
        visit_mut::visit_type_reference_mut(self, node);
    }

    fn visit_lifetime_mut(&mut self, node: &mut Lifetime) {
        if node.ident == "_" {
            *node = self.fresh();
        }
        if node.ident != "static" {
            self.used.insert(node.clone());
        }
    }

    // In a function type, the lifetimes belong to that type.
    fn visit_type_bare_fn_mut(&mut self, _: &mut syn::TypeBareFn) {}
    fn visit_parenthesized_generic_arguments_mut(
        &mut self,
        _: &mut syn::ParenthesizedGenericArguments,
    ) {
    }
}

fn expand(input: DeriveInput) -> Result<TokenStream> {
    let (mut context, mut bound) = (None, None);
    for (at, option) in options(&input.attrs)? {
        match option {
            Opt::Context(ty) => set(&mut context, ty, at)?,
            Opt::Bound(predicates) => set(&mut bound, predicates, at)?,
            _ => return Err(Error::new(at, "a type accepts only `context` and `bound`")),
        }
    }

    let mut generics = input.generics.clone();
    let mut lifetimes = Lifetimes { used: BTreeSet::new(), elided: 0 };
    let cx: Type = match context {
        Some(mut ty) => {
            lifetimes.visit_type_mut(&mut ty);
            ty
        }
        None => {
            generics.params.push(parse_quote!(__C: ?::core::marker::Sized));
            parse_quote!(__C)
        }
    };
    add_lifetimes(&mut generics, &lifetimes.used);
    let params: Vec<Ident> = input.generics.type_params().map(|p| p.ident.clone()).collect();
    let bounds = bound.unwrap_or_else(|| {
        params.iter().map(|p| parse_quote!(#p: ::plausible::Plausible<'__arb, #cx>)).collect()
    });
    if !bounds.is_empty() {
        generics.make_where_clause().predicates.extend(bounds);
    }

    let body = match &input.data {
        Data::Struct(data) => {
            let value = construct(quote!(Self), &data.fields, &cx)?;
            quote!(::core::result::Result::Ok(#value))
        }
        Data::Enum(data) => choose(&input.ident, data, &cx)?,
        Data::Union(_) => {
            return Err(Error::new_spanned(&input.ident, "cannot derive for a union"));
        }
    };

    let name = &input.ident;
    let (impl_generics, _, where_clause) = generics.split_for_impl();
    let (_, type_generics, _) = input.generics.split_for_impl();
    Ok(quote! {
        #[automatically_derived]
        impl #impl_generics ::plausible::Plausible<'__arb, #cx> for #name #type_generics #where_clause {
            fn arbitrary_in(
                __u: &mut ::plausible::Unstructured<'__arb>,
                __cx: &mut #cx,
            ) -> ::plausible::Result<Self> {
                #body
            }
        }
    })
}

/// Adds the lifetime of the bytes, and each lifetime that only the context has.
///
/// A lifetime that only the type has must be a borrow from the bytes, so the bytes outlive it.
/// One that the context has too, such as that of an arena, has no relation to the bytes.
fn add_lifetimes(generics: &mut Generics, context: &BTreeSet<Lifetime>) {
    let own: BTreeSet<Lifetime> = generics.lifetimes().map(|p| p.lifetime.clone()).collect();
    let mut bytes: LifetimeParam = parse_quote!('__arb);
    bytes.bounds.extend(own.difference(context).cloned());
    let extra = context.difference(&own).map(|l| parse_quote!(#l));
    let first = std::iter::once(syn::GenericParam::Lifetime(bytes)).chain(extra);
    generics.params = first.chain(std::mem::take(&mut generics.params)).collect();
}

/// The body for an enum: collect the possible variants, then choose one.
fn choose(name: &Ident, data: &syn::DataEnum, cx: &Type) -> Result<TokenStream> {
    let (mut offers, mut arms) = (Vec::new(), Vec::new());
    for variant in &data.variants {
        let (mut when, mut skip) = (None, None);
        for (at, option) in options(&variant.attrs)? {
            match option {
                Opt::When(condition) => set(&mut when, condition, at)?,
                Opt::Skip => set(&mut skip, (), at)?,
                _ => return Err(Error::new(at, "a variant accepts only `when` and `skip`")),
            }
        }
        // Check the fields of a skipped variant too.
        let ident = &variant.ident;
        let value = construct(quote!(Self::#ident), &variant.fields, cx)?;
        if skip.is_some() {
            continue;
        }
        let index = arms.len();
        let offer = quote! { __open[__len] = #index; __len += 1; };
        offers.push(match when {
            Some(condition) => {
                quote!(if ::plausible::__private::when::<#cx>(&*__cx, #condition) { #offer })
            }
            None => offer,
        });
        arms.push(quote!(#index => #value));
    }
    if arms.is_empty() {
        return Err(Error::new_spanned(name, "this enum has no variant to generate"));
    }
    let count = arms.len();
    Ok(quote! {
        let __progress = ::plausible::__private::Progress::check(__u)?;
        let mut __open = [0usize; #count];
        let mut __len = 0usize;
        #(#offers)*
        if __len == 0 {
            return ::core::result::Result::Err(::plausible::Error::IncorrectFormat);
        }
        ::core::result::Result::Ok(match __open[__u.choose_index(__len)?] {
            #(#arms,)*
            _ => ::core::unreachable!(),
        })
    })
}

/// An expression that generates each field, in order.
fn construct(path: TokenStream, fields: &Fields, cx: &Type) -> Result<TokenStream> {
    let values = fields.iter().map(|f| field(f, cx)).collect::<Result<Vec<_>>>()?;
    Ok(match fields {
        Fields::Named(named) => {
            let names = named.named.iter().map(|f| &f.ident);
            quote!(#path { #(#names: #values),* })
        }
        Fields::Unnamed(_) => quote!(#path(#(#values),*)),
        Fields::Unit => path,
    })
}

fn field(field: &syn::Field, cx: &Type) -> Result<TokenStream> {
    let ty = &field.ty;
    let mut source = None;
    for (at, option) in options(&field.attrs)? {
        let value = match option {
            Opt::With(function) => {
                quote!(::plausible::__private::with::<#cx, #ty>(__u, __cx, #function)?)
            }
            Opt::Plain => quote!(<#ty as ::plausible::Arbitrary<'__arb>>::arbitrary(__u)?),
            Opt::Default => quote!(<#ty as ::core::default::Default>::default()),
            Opt::Value(value) => value.into_token_stream(),
            _ => {
                return Err(Error::new(
                    at,
                    "a field accepts only `with`, `plain`, `default` and `value`",
                ));
            }
        };
        set(&mut source, value, at)?;
    }
    // The span puts "cannot be generated in the context" on the type of the field.
    Ok(source.unwrap_or_else(|| {
        quote::quote_spanned!(syn::spanned::Spanned::span(ty)=>
            <#ty as ::plausible::Plausible<'__arb, #cx>>::arbitrary_in(__u, __cx)?)
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn error(input: DeriveInput) -> String {
        expand(input).expect_err("the derive must refuse this").to_string()
    }

    #[test]
    fn refuses_misplaced_and_conflicting_options() {
        let e = error(parse_quote!(
            #[plausible(when = f)]
            struct S;
        ));
        assert_eq!(e, "a type accepts only `context` and `bound`");
        let e = error(parse_quote!(
            enum E {
                #[plausible(plain)]
                A,
            }
        ));
        assert_eq!(e, "a variant accepts only `when` and `skip`");
        let e = error(parse_quote!(
            struct S {
                #[plausible(skip)]
                a: u8,
            }
        ));
        assert_eq!(e, "a field accepts only `with`, `plain`, `default` and `value`");
        let e = error(parse_quote!(
            struct S {
                #[plausible(plain, default)]
                a: u8,
            }
        ));
        assert_eq!(e, "this conflicts with an earlier option");
        let e = error(parse_quote!(
            #[plausible(contxt = C)]
            struct S;
        ));
        assert_eq!(e, "unknown option `contxt`");
    }

    #[test]
    fn refuses_types_with_no_value_to_generate() {
        assert_eq!(
            error(parse_quote!(
                enum E {}
            )),
            "this enum has no variant to generate"
        );
        let e = error(parse_quote!(
            enum E {
                #[plausible(skip)]
                A,
            }
        ));
        assert_eq!(e, "this enum has no variant to generate");
        assert_eq!(error(parse_quote!(union U { a: u8 })), "cannot derive for a union");
    }
}
