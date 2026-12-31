//! A tree in a `bumpalo` arena. The context is the arena.
//!
//! `Arbitrary` has no way to receive the `&Bump` that each allocation needs. The orphan rule stops
//! an impl for the types of `bumpalo` here, so a small wrapper holds the box.

use bumpalo::Bump;
use plausible::{Plausible, Result, Unstructured, UnstructuredExt};

#[derive(Debug)]
struct ABox<'bump, T>(#[allow(dead_code)] bumpalo::boxed::Box<'bump, T>);

impl<'a, 'bump, T> Plausible<'a, &'bump Bump> for ABox<'bump, T>
where
    T: Plausible<'a, &'bump Bump>,
{
    fn arbitrary_in(u: &mut Unstructured<'a>, bump: &mut &'bump Bump) -> Result<Self> {
        let value = u.arbitrary_in(bump)?;
        Ok(ABox(bumpalo::boxed::Box::new_in(value, bump)))
    }
}

#[derive(Debug, Plausible)]
#[plausible(context = &'bump Bump)]
#[allow(dead_code)]
enum Tree<'bump> {
    Leaf(u8),
    Node(ABox<'bump, Tree<'bump>>, ABox<'bump, Tree<'bump>>),
}

fn main() -> Result<()> {
    let bump = Bump::new();
    let bytes = [1, 1, 0, 7, 1, 0, 3, 0, 9, 0, 5];
    let tree: Tree = Unstructured::new(&bytes).arbitrary_in(&mut &bump)?;
    println!("{tree:#?}");
    println!("{} bytes in the arena", bump.allocated_bytes());
    Ok(())
}
