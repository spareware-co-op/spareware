struct A;
struct B;

impl A {
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        Self
    }
}

impl B {
    pub fn new() -> Self {
        Self
    }
}
