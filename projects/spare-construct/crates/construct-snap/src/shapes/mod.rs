//! The shapes a snap finds points on, each in its own file, holding its type (named as the file,
//! in upper camel case), how a kind's questions are answered on it ([`crate::Shape`]), and how it
//! is read from the page's JSON (a constant `SHAPE`). The build script lists the files
//! (`build.rs`), so a new shape (an ellipse, a spline) is a new file here and nothing else.

include!(concat!(env!("OUT_DIR"), "/shapes.rs"));
