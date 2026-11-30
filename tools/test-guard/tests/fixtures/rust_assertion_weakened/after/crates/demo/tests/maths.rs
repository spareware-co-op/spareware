#[test]
fn adds() {
    assert!(add(1, 2) > 0);
    assert!((measure() - 1.0).abs() < 1e-9);
}

#[test]
fn subtracts() {
    assert_eq!(sub(3, 2), 1);
}
