//! What the derive generates.

use plausible::{Arbitrary, Error, Plain, Plausible, Result, Unstructured, UnstructuredExt};
use std::collections::{BTreeMap, HashMap, HashSet};

/// Bytes with no pattern that a test could depend on: SplitMix64.
fn bytes(seed: u64, len: usize) -> Vec<u8> {
    let mut state = seed;
    std::iter::repeat_with(|| {
        state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        (z ^ (z >> 31)) as u8
    })
    .take(len)
    .collect()
}

#[derive(Default)]
struct Names {
    names: Vec<String>,
    picked: Vec<usize>,
}

fn names(all: &[&str]) -> Names {
    Names { names: all.iter().map(|s| s.to_string()).collect(), picked: vec![] }
}

#[derive(Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
struct Name(String);

impl<'a> Plausible<'a, Names> for Name {
    fn arbitrary_in(u: &mut Unstructured<'a>, cx: &mut Names) -> Result<Self> {
        let index = u.choose_index(cx.names.len())?;
        cx.picked.push(index);
        Ok(Name(cx.names[index].clone()))
    }
}

#[test]
fn context_reaches_the_elements_of_every_container() {
    #[derive(Plausible)]
    #[plausible(context = Names)]
    struct Everything {
        vec: Vec<(Name, u32)>,
        option: Option<Box<Name>>,
        map: HashMap<Name, Vec<Name>>,
        tree: BTreeMap<u8, Name>,
        set: HashSet<Name>,
        array: [Name; 3],
        result: std::result::Result<Name, String>,
        slice: std::sync::Arc<[Name]>,
    }

    let mut cx = names(&["a", "b"]);
    let mut expected = 0;
    for seed in 0..500 {
        let bytes = bytes(seed, 256);
        let e: Everything = Unstructured::new(&bytes).arbitrary_in(&mut cx).unwrap();
        let mut found: Vec<&Name> = e.vec.iter().map(|(name, _)| name).collect();
        found.extend(e.option.as_deref());
        found.extend(e.map.iter().flat_map(|(k, v)| std::iter::once(k).chain(v)));
        found.extend(e.tree.values());
        found.extend(&e.set);
        found.extend(&e.array);
        found.extend(e.result.as_ref().ok());
        found.extend(e.slice.iter());
        assert!(found.iter().all(|name| cx.names.contains(&name.0)));
        expected += found.len();
    }
    // Maps and sets drop duplicates, so the context saw at least as many as the values hold.
    assert!(cx.picked.len() >= expected && expected > 1500);
}

#[test]
fn fields_are_generated_in_order_and_see_earlier_changes() {
    #[derive(Plausible)]
    #[plausible(context = Vec<u8>)]
    struct Declares {
        #[plausible(with = |u, cx| { let v = u.arbitrary()?; cx.push(v); Ok(v) })]
        declared: u8,
        #[plausible(with = |u, cx| u.choose(cx).copied())]
        used: u8,
    }
    let d: Declares = Unstructured::new(&[42, 9]).arbitrary_in(&mut Vec::new()).unwrap();
    assert_eq!((d.declared, d.used), (42, 42));
}

#[derive(Debug, PartialEq, Plausible)]
#[plausible(context = Names)]
enum Guarded {
    #[plausible(when = |cx| !cx.names.is_empty())]
    One(Name),
    #[plausible(when = has_two)]
    Two(Name, Name),
    #[plausible(skip)]
    #[allow(dead_code)]
    Never,
}

fn has_two(cx: &Names) -> bool {
    cx.names.len() >= 2
}

#[test]
fn a_variant_is_offered_only_when_its_condition_is_true() {
    let bytes = bytes(1, 4096);
    let mut u = Unstructured::new(&bytes);
    let mut sample = |cx: &mut Names| {
        (0..200).map(|_| u.arbitrary_in::<Guarded, _>(cx)).collect::<Result<Vec<_>>>()
    };
    let one = sample(&mut names(&["a"])).unwrap();
    assert!(one.iter().all(|g| matches!(g, Guarded::One(_))));
    let two = sample(&mut names(&["a", "b"])).unwrap();
    assert!(two.iter().any(|g| matches!(g, Guarded::One(_))));
    assert!(two.iter().any(|g| matches!(g, Guarded::Two(..))));
    assert!(!two.contains(&Guarded::Never));
    assert!(matches!(sample(&mut names(&[])), Err(Error::IncorrectFormat)));
}

#[derive(Debug, PartialEq, Arbitrary)]
struct Foreign(u8);

#[test]
fn field_options_choose_the_source_of_the_value() {
    #[derive(Plausible)]
    #[plausible(context = Names)]
    struct Sources {
        #[plausible(plain)]
        plain: Foreign,
        wrapped: Option<Plain<Foreign>>,
        #[plausible(default)]
        default: u8,
        #[plausible(value = 40 + 2)]
        value: u8,
    }
    let s: Sources = Unstructured::new(&[5, 1, 6]).arbitrary_in(&mut names(&[])).unwrap();
    assert_eq!(s.plain, Foreign(5));
    assert_eq!(s.wrapped, Some(Plain(Foreign(6))));
    assert_eq!((s.default, s.value), (0, 42));
}

#[test]
fn without_a_context_option_a_type_works_in_every_context() {
    #[derive(Debug, PartialEq, Plausible)]
    struct Pair<T>(T, u8);

    #[derive(Plausible)]
    struct Empty;

    let mut u = Unstructured::new(&[0, 1, 2, 3]);
    let in_names: Pair<Name> = u.arbitrary_in(&mut names(&["a"])).unwrap();
    assert_eq!(in_names.0.0, "a");
    let _: Pair<u8> = u.arbitrary_in(&mut ()).unwrap();
    let _: Empty = u.arbitrary_in("an unsized context".to_string().as_mut_str()).unwrap();
}

#[test]
fn lifetimes_of_the_type_the_context_and_the_bytes_are_separate() {
    struct Scope<'cat> {
        catalog: &'cat [&'static str],
    }

    // From the bytes.
    #[derive(Plausible)]
    struct Borrows<'x> {
        text: &'x str,
        raw: &'x [u8],
    }
    // From the context: the value lives longer than the bytes.
    #[derive(Plausible)]
    #[plausible(context = Scope<'cat>)]
    struct Ref<'cat> {
        #[plausible(with = |u, cx| { let c: &'cat [&'static str] = cx.catalog; u.choose_index(c.len()).map(|i| &c[i]) })]
        table: &'cat &'static str,
    }
    // The type has no lifetime, and the context leaves its own out.
    #[derive(Plausible)]
    #[plausible(context = Scope<'_>)]
    struct Count(#[plausible(with = |_, cx| Ok(cx.catalog.len()))] usize);

    let catalog = ["a", "b"];
    let mut scope = Scope { catalog: &catalog };
    let table = {
        let short = bytes(3, 8);
        Unstructured::new(&short).arbitrary_in::<Ref, _>(&mut scope).unwrap().table
    };
    assert!(catalog.contains(table));
    let count: Count = Unstructured::new(&[]).arbitrary_in(&mut scope).unwrap();
    assert_eq!(count.0, 2);
    let bytes = bytes(4, 64);
    let b: Borrows = Unstructured::new(&bytes).arbitrary_in(&mut scope).unwrap();
    assert!(b.text.len() + b.raw.len() <= 64);
}

#[test]
fn a_bound_replaces_the_bounds_of_the_derive() {
    trait Table {
        type Key;
    }
    struct Users;
    impl Table for Users {
        type Key = u8;
    }
    #[derive(Plausible)]
    #[plausible(context = Names, bound = "T: Table, T::Key: for<'z> Plausible<'z, Names>")]
    struct Row<T: Table> {
        key: T::Key,
    }
    let row: Row<Users> = Unstructured::new(&[7]).arbitrary_in(&mut names(&[])).unwrap();
    assert_eq!(row.key, 7);
}

#[test]
fn recursion_ends_when_the_bytes_do() {
    // A leaf first: the value is complete.
    #[derive(Plausible)]
    enum Good {
        Leaf,
        Node(Box<Good>, Box<Good>),
    }
    fn leaves(g: &Good) -> usize {
        match g {
            Good::Leaf => 1,
            Good::Node(a, b) => leaves(a) + leaves(b),
        }
    }
    let g: Good = Unstructured::new(&[1; 50]).arbitrary_in(&mut ()).unwrap();
    assert_eq!(leaves(&g), 51);

    // Recursion first, or no choice at all: an error, not a stack overflow.
    #[derive(Debug, Plausible)]
    #[allow(dead_code)]
    enum Bad {
        Node(Box<Bad>),
        Leaf,
    }
    #[derive(Debug, Plausible)]
    #[allow(dead_code)]
    enum Endless {
        Only(Box<Endless>),
    }
    for _ in 0..2 {
        let bad = Unstructured::new(&[]).arbitrary_in::<Bad, _>(&mut ());
        assert!(matches!(bad, Err(Error::NotEnoughData)));
        let endless = Unstructured::new(&[1; 50]).arbitrary_in::<Endless, _>(&mut ());
        assert!(matches!(endless, Err(Error::NotEnoughData)));
    }
    // The guard counts nesting, not siblings.
    let mut u = Unstructured::new(&[]);
    for _ in 0..1000 {
        assert!(matches!(u.arbitrary_in(&mut ()), Ok(Good::Leaf)));
    }
}

#[test]
fn the_same_bytes_and_context_give_the_same_value() {
    let bytes = bytes(9, 512);
    let sample = || {
        Unstructured::new(&bytes)
            .arbitrary_in::<Vec<(Guarded, i64)>, _>(&mut names(&["a", "b", "c"]))
            .unwrap()
    };
    assert_eq!(sample(), sample());
}
