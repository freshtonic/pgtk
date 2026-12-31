//! A test script for a shop. Each step refers only to things that earlier steps made.
//!
//! The context is the state of the shop, as the script would leave it. Each step changes it, so
//! the next step sees the change.

use plausible::{Plausible, Result, Unstructured, UnstructuredExt};

#[derive(Default)]
struct Shop {
    customers: u32,
    /// The orders that nobody has paid for yet.
    unpaid: Vec<u32>,
    orders: u32,
}

#[derive(Debug, Plausible)]
#[plausible(context = Shop)]
#[allow(dead_code, reason = "only `Debug` reads the fields")]
enum Step {
    AddCustomer(#[plausible(with = new_customer)] u32),
    #[plausible(when = |shop| shop.customers > 0)]
    PlaceOrder {
        #[plausible(with = |u, shop| u.int_in_range(1..=shop.customers))]
        customer: u32,
        #[plausible(with = new_order)]
        order: u32,
        #[plausible(with = |u, _| u.int_in_range(1..=9))]
        quantity: u8,
        gift: bool,
    },
    #[plausible(when = |shop| !shop.unpaid.is_empty())]
    Pay(#[plausible(with = pay)] u32),
}

fn new_customer(_: &mut Unstructured, shop: &mut Shop) -> Result<u32> {
    shop.customers += 1;
    Ok(shop.customers)
}

fn new_order(_: &mut Unstructured, shop: &mut Shop) -> Result<u32> {
    shop.orders += 1;
    shop.unpaid.push(shop.orders);
    Ok(shop.orders)
}

fn pay(u: &mut Unstructured, shop: &mut Shop) -> Result<u32> {
    let index = u.choose_index(shop.unpaid.len())?;
    // Nobody can pay for the same order twice.
    Ok(shop.unpaid.remove(index))
}

/// Random-looking bytes. A fuzzer gives you these. Change the seed to get other values.
fn bytes(mut seed: u64, len: usize) -> Vec<u8> {
    let next = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed as u8
    };
    std::iter::repeat_with(next).take(len).collect()
}

fn main() -> Result<()> {
    let bytes = bytes(2026, 200);
    let mut u = Unstructured::new(&bytes);
    let mut shop = Shop::default();
    for _ in 0..12 {
        println!("{:?}", u.arbitrary_in::<Step, _>(&mut shop)?);
    }
    Ok(())
}
