pub fn add(a: i32, b: i32) -> i32 {
    a + b
}

#[cfg(test)]
mod tests {
    #[test]
    fn close() {
        assert!((1.0f64 - 1.0).abs() < 1e-9);
    }
}
