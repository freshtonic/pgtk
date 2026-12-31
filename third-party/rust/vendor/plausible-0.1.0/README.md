# plausible

**Random values that make sense in context.**

`plausible` is [`arbitrary`](https://docs.rs/arbitrary) with one more input: a context that you
build at run time. `arbitrary` can give you any value of a type. `plausible` can give you a value
that fits the tables in *this* database, the variables in *this* scope, or the users in *this* test.

```rust
use plausible::{Plausible, Result, Unstructured, UnstructuredExt};

/// The context: what exists in this run.
struct Shop {
    customers: Vec<u32>,
    coupons: Vec<String>,
}

fn customer(u: &mut Unstructured, shop: &mut Shop) -> Result<u32> {
    u.choose(&shop.customers).copied()
}

fn coupon(u: &mut Unstructured, shop: &mut Shop) -> Result<String> {
    u.choose(&shop.coupons).cloned()
}

#[derive(Debug, Plausible)]
#[plausible(context = Shop)]
enum Discount {
    None,
    Percent(u8),
    // Offered only when the shop has a coupon.
    #[plausible(when = |shop| !shop.coupons.is_empty())]
    Coupon(#[plausible(with = coupon)] String),
}

#[derive(Debug, Plausible)]
#[plausible(context = Shop)]
struct Order {
    #[plausible(with = customer)]
    customer: u32,
    lines: Vec<(String, u8)>,
    discount: Discount,
}

let mut shop = Shop { customers: vec![17, 42], coupons: vec![] };
let bytes = [3, 141, 59, 26, 53, 58, 97, 93, 23, 84];
let order: Order = Unstructured::new(&bytes).arbitrary_in(&mut shop)?;

assert!(shop.customers.contains(&order.customer));
assert!(!matches!(order.discount, Discount::Coupon(_)));
# Ok::<(), plausible::Error>(())
```

## How it works

There is one trait:

```rust,ignore
pub trait Plausible<'a, C: ?Sized>: Sized {
    fn arbitrary_in(u: &mut Unstructured<'a>, cx: &mut C) -> Result<Self>;
}
```

- **It uses the `Unstructured` of `arbitrary`**, so it works with each fuzzer that feeds
  `arbitrary`, such as `cargo fuzz`.
- **Plain types work in every context.** `u32`, `String`, `Vec<T>`, `Option<T>`, tuples and maps
  need no annotation, and containers pass the context to their elements.
- **The context is mutable.** A value can change what is valid for the next one: a `let` brings a
  variable into scope, and a `FROM` clause brings columns into scope.
- **Dead ends are avoided, not retried.** `when` removes a variant that cannot succeed before the
  choice is made.

## The derive

| Where | Option | What it does |
|---|---|---|
| Type | `context = Type` | The context. Without it, the type works in every context. |
| Type | `bound = "T: Bound"` | Replaces the bounds that the derive puts on the type parameters. |
| Variant | `when = condition` | Offers the variant only when `Fn(&Context) -> bool` is true. |
| Variant | `skip` | Never generates the variant. |
| Field | `with = function` | Calls `FnOnce(&mut Unstructured, &mut Context) -> Result<Field>`. |
| Field | `plain` | Uses the `Arbitrary` impl of the field, without the context. |
| Field | `default` | Uses `Default::default()`. |
| Field | `value = expression` | Uses that value. |

Write each as `#[plausible(...)]`. Fields are generated in the order that you declare them.

For a type of another crate that has only `Arbitrary`, use `plain` on the field, or the wrapper
`Plain<T>` inside a container.

**Put a variant that does not recurse first.** When the bytes run out, a derived enum takes the
first variant that is possible. Also keep a depth limit in the context of a recursive type, as the
`scopes` example does: a long input can otherwise nest deeply enough to overflow the stack.

## In a fuzz target

```rust,ignore
fuzz_target!(|data: &[u8]| {
    let mut shop = Shop { customers: vec![17, 42], coupons: vec!["SPRING".into()] };
    if let Ok(order) = Unstructured::new(data).arbitrary_in::<Order, _>(&mut shop) {
        place(order);
    }
});
```

## Examples

They are in `examples/` of this crate, and `catalog-sql` is in `examples/` of the workspace.

| Example | What it shows |
|---|---|
| `orders` | A test script for a shop, in which each step refers to what earlier steps made. |
| `scopes` | Programs in a small language, in which each variable is in scope and each expression has the right type. |
| `arena` | A tree in a `bumpalo` arena, with the arena as the context. |
| `catalog-sql` | `SELECT` statements that are valid in the catalog of a PostgreSQL database, checked by `pgtk-analyze` and, if you give one, by a server. |

```sh
cargo run --example orders
cargo run --example scopes
cargo run --example arena
cargo run --release -p catalog-sql        # the first build takes some minutes
```

## Differences from `arbitrary`

- There is no `size_hint` and no `arbitrary_take_rest`. A collection asks for one bit after each
  element to decide if it continues.
- The same bytes do not give the same value as `arbitrary` for each type.
- There is no blanket impl for the types that have `Arbitrary`: it would conflict with the impl for
  `Vec<T>`, and the context could not reach the elements.

## Licence

MIT.
