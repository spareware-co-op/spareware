#[test]
fn adds() {
    assert_eq!(add(1, 2), 3);
    assert!((measure() - 1.0).abs() < 1e-3);
}

#[test]
fn subtracts() {
    assert_eq!(sub(3, 2), 1);
}
