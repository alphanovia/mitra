// mitra: implements Cart
#[cfg_attr(test, derive(mitra::Observe))]
pub struct Cart {
    pub items: u32,
    pub cents: u32,
}

// mitra: implements Shop::shipping
pub fn shipping(cents: u32) -> u32 {
    if cents >= 5000 { 0 } else { 499 }
}

// mitra: implements Shop::total
pub fn total(cart: &Cart) -> u32 {
    cart.cents + shipping(cart.cents)
}

#[cfg(test)]
mod tests {
    use super::*;
    use mitra::assert_eq;

    #[test]
    fn small_orders_pay() {
        assert_eq!(shipping(1000), 499);
    }

    #[test]
    fn big_orders_ship_free() {
        assert_eq!(shipping(5000), 0);
    }

    #[test]
    fn total_adds_shipping() {
        let cart = Cart { items: 1, cents: 1000 };
        assert_eq!(total(&cart), 1499);
    }
}
