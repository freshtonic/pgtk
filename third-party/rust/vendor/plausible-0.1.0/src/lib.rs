#![doc = include_str!("../README.md")]

mod impls;

pub use arbitrary;
pub use arbitrary::{Arbitrary, Error, Result, Unstructured};
#[cfg(feature = "derive")]
pub use plausible_derive::Plausible;

/// A type whose values can be generated from unstructured bytes, given a context `C`.
///
/// This is [`Arbitrary`] with one more input. The context says what makes sense at this point in
/// this run: which tables exist, which variables are in scope, which arena to allocate in.
///
/// `C` is a type parameter, not an associated type. So a type that needs no context, such as
/// `u32`, implements the trait for every `C`, and a container passes on the context that its
/// elements need. You can use them in a contextual type with no annotation.
///
/// The context is `&mut`, so that a value generated early can change what is valid later. To
/// generate in an inner scope, change the context, generate, and change it back.
///
/// ```
/// use plausible::{Plausible, Result, Unstructured, UnstructuredExt};
///
/// struct Catalog { tables: Vec<String> }
///
/// struct Table(String);
///
/// impl<'a> Plausible<'a, Catalog> for Table {
///     fn arbitrary_in(u: &mut Unstructured<'a>, cx: &mut Catalog) -> Result<Self> {
///         Ok(Table(u.choose(&cx.tables)?.clone()))
///     }
/// }
///
/// let mut catalog = Catalog { tables: vec!["users".into(), "orders".into()] };
/// let mut u = Unstructured::new(&[7, 1, 9, 3, 5]);
/// let picks: Vec<(Table, u8)> = u.arbitrary_in(&mut catalog)?;
/// assert!(picks.iter().all(|(table, _)| catalog.tables.contains(&table.0)));
/// # Ok::<(), plausible::Error>(())
/// ```
///
/// # Termination
///
/// When the bytes run out, [`Unstructured`] gives zeros. Then an `Option` is `None`, a collection
/// ends, and a derived enum takes the first variant that its `when` conditions permit. Put a
/// variant that does not recurse first. A derived enum that nests many times and reads no bytes
/// gives [`Error::NotEnoughData`], so that it cannot recurse forever.
#[diagnostic::on_unimplemented(
    message = "`{Self}` cannot be generated in the context `{C}`",
    label = "needs `Plausible<'_, {C}>`",
    note = "if `{Self}` implements `Arbitrary`, put `#[plausible(plain)]` on the field, or use `Plain<{Self}>`",
    note = "if this is a derive, name the context on the type: `#[plausible(context = MyContext)]`"
)]
pub trait Plausible<'a, C: ?Sized>: Sized {
    /// Generates a value of `Self` that makes sense in `cx`.
    fn arbitrary_in(u: &mut Unstructured<'a>, cx: &mut C) -> Result<Self>;
}

mod sealed {
    pub trait Sealed {}
    impl Sealed for arbitrary::Unstructured<'_> {}
}

/// Contextual methods for [`Unstructured`].
pub trait UnstructuredExt<'a>: sealed::Sealed {
    /// Generates a value in a context: [`Unstructured::arbitrary`], with a context.
    fn arbitrary_in<T, C>(&mut self, cx: &mut C) -> Result<T>
    where
        T: Plausible<'a, C>,
        C: ?Sized;

    /// Generates a collection, one element at a time. It ends at random, or when the bytes run
    /// out: [`Unstructured::arbitrary_iter`], with a context.
    fn arbitrary_collection_in<T, C, B>(&mut self, cx: &mut C) -> Result<B>
    where
        T: Plausible<'a, C>,
        C: ?Sized,
        B: FromIterator<T>;
}

impl<'a> UnstructuredExt<'a> for Unstructured<'a> {
    fn arbitrary_in<T, C>(&mut self, cx: &mut C) -> Result<T>
    where
        T: Plausible<'a, C>,
        C: ?Sized,
    {
        T::arbitrary_in(self, cx)
    }

    fn arbitrary_collection_in<T, C, B>(&mut self, cx: &mut C) -> Result<B>
    where
        T: Plausible<'a, C>,
        C: ?Sized,
        B: FromIterator<T>,
    {
        std::iter::from_fn(|| match self.arbitrary::<bool>() {
            Ok(true) => Some(T::arbitrary_in(self, cx)),
            Ok(false) => None,
            Err(error) => Some(Err(error)),
        })
        .collect()
    }
}

/// Uses a type that has only [`Arbitrary`] in any context. The context is ignored.
///
/// A blanket impl for each `Arbitrary` type would conflict with the impls for the containers, so
/// this step is explicit. On a field of a derived type, use `#[plausible(plain)]` instead.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Plain<T>(pub T);

impl<'a, C: ?Sized, T: Arbitrary<'a>> Plausible<'a, C> for Plain<T> {
    fn arbitrary_in(u: &mut Unstructured<'a>, _: &mut C) -> Result<Self> {
        T::arbitrary(u).map(Plain)
    }
}

/// Support for the code that the derive generates. Not a public interface.
#[doc(hidden)]
pub mod __private {
    use super::{Error, Result, Unstructured};
    use std::cell::Cell;

    /// Calls a `with` function. The signature lets the compiler infer the types of a closure.
    pub fn with<'a, C: ?Sized, T>(
        u: &mut Unstructured<'a>,
        cx: &mut C,
        f: impl FnOnce(&mut Unstructured<'a>, &mut C) -> Result<T>,
    ) -> Result<T> {
        f(u, cx)
    }

    /// Calls a `when` condition.
    pub fn when<C: ?Sized>(cx: &C, f: impl FnOnce(&C) -> bool) -> bool {
        f(cx)
    }

    /// The nested enums that may read no bytes. A generator that ends does not come near it.
    const MAX_STALLED: u32 = 128;

    thread_local! {
        /// The bytes left when the innermost enum started, and how many enums in a row have
        /// started with that many.
        static STALLED: Cell<(usize, u32)> = const { Cell::new((usize::MAX, 0)) };
    }

    /// Stops an enum that recurses and reads no bytes. Keep it until the value is complete.
    pub struct Progress((usize, u32));

    impl Progress {
        pub fn check(u: &Unstructured<'_>) -> Result<Self> {
            let outer = STALLED.get();
            let stalled = if outer.0 == u.len() { outer.1 + 1 } else { 0 };
            if stalled > MAX_STALLED {
                return Err(Error::NotEnoughData);
            }
            STALLED.set((u.len(), stalled));
            Ok(Progress(outer))
        }
    }

    impl Drop for Progress {
        fn drop(&mut self) {
            STALLED.set(self.0);
        }
    }
}
