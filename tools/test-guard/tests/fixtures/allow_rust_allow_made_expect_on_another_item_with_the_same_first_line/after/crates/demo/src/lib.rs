struct A;
struct B;

impl A {
    pub fn new() -> Self {
        Self
    }
}

impl B {
    #[expect(clippy::new_without_default)]
    pub fn new() -> Self {
        Self
    }
}
