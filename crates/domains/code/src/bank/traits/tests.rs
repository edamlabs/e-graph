use crate::bank::traits::PROVENANCE;

#[test]
fn provenance_names_the_product_and_its_domain() {
    assert_eq!(PROVENANCE, concat!("egraph-code@", env!("CARGO_PKG_VERSION")));
}
