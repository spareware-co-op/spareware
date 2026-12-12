//! How a stacked wall's recipe reads its parts (the server's half of [`super`]): `{"wall":"stack"}`
//! filled, before the shape is built, with each part of the element's stacked wall type, its
//! layers read from its own wall type. [`crate::parameters::recipe_at`] fills it, so what a
//! command checks and what a wall is built from cannot differ.
//!
//! - Each part's layers are its type's, listed as a layered wall's are ([`crate::walls`]), laid out
//!   on the stack's alignment line on the wall's side (the instance's `wall.flipped`) and moved
//!   across by the part's offset (construct-walls' `Stack::part_offsets`); its wrapping is its
//!   type's, replaced by the wall's own where its record gives one, as a layered wall's is.
//! - A part whose type is missing, is not a wall type of layers, or is itself stacked is the build
//!   failure `BadWallType`, naming the part: a stack is made of wall types, never of another
//!   stack. So is a part whose type's layers change up its height (job 28.35): not built in a
//!   stack yet.
//! - [`reads`]: what a stacked wall reads beyond its own type: each part's type, so a change to
//!   one builds every stacked wall of a stack that holds it again.

use crate::parameters::{At, Context, read_context_at, read_type_at, type_of};
use construct_model::element::Element;
use construct_model::geometry::{GeometryError, Recipe};
use construct_params::Value;
use construct_types::ElementType;
use construct_walls::{
    OwnWrap, PartHeight, Stack, WRAPPING, WallError, assembly_of, is_stacked_type, placement,
    stack_of,
};
use kit_core::Id;
use kit_store::{Reader, StoreError};
use serde_json::{Value as Json, json};
use std::collections::BTreeSet;

fn failure(code: &str, message: String) -> GeometryError {
    GeometryError {
        code: code.to_owned(),
        message,
    }
}

/// What a stacked wall's parts are read against: the document, as it stands `at` that state, and
/// the element with its own type.
pub struct Parts<'a> {
    /// The project.
    pub project: &'a Id,
    /// The document.
    pub document: &'a Id,
    /// The document's parameters and categories.
    pub context: &'a Context,
    /// The stacked wall.
    pub element: &'a Element,
    /// Its type, if it names one.
    pub ty: Option<&'a ElementType>,
    /// Which state of the document.
    pub at: At,
}

impl Parts<'_> {
    /// `recipe` with each `{"wall":"stack"}` argument filled with the parts of the element's
    /// stacked wall type; a recipe that reads none is returned as it is.
    ///
    /// # Errors
    /// A [`StoreError`] when the store fails. The inner error is the build failure: `NoWallType`
    /// for a wall that names no type, `BadWallType` for a type that is not a stacked wall type or a
    /// part that cannot be read, and `BadWrapping` for the wall's own wrapping.
    pub async fn filled<R: Reader>(
        &self,
        reader: &mut R,
        recipe: Recipe,
    ) -> Result<Result<Recipe, GeometryError>, StoreError> {
        if !super::reads_stack(&recipe) {
            return Ok(Ok(recipe));
        }
        let Some(ty) = self.ty else {
            return Ok(Err(failure(
                "NoWallType",
                "its parts are read from its stacked wall type, and it names none".to_owned(),
            )));
        };
        let bad = |why: String| failure("BadWallType", format!("its type {}: {why}", ty.id()));
        let stack = match stack_of(ty) {
            Ok(stack) => stack,
            Err(e) => return Ok(Err(bad(e.to_string()))),
        };
        let flipped = match self
            .context
            .instance(self.element, ty)
            .and_then(|instance| {
                placement(&self.context.params, ty, &instance).map_err(|e| e.to_string())
            }) {
            Ok((_, flipped)) => flipped,
            Err(why) => return Ok(Err(bad(why))),
        };
        let own = match OwnWrap::from_json(recipe.args.get(WRAPPING)) {
            Ok(own) => own,
            Err(e) => return Ok(Err(failure("BadWrapping", e.to_string()))),
        };
        let mut listed = Vec::with_capacity(stack.parts().len());
        for at in 0..stack.parts().len() {
            let part = match self.part(reader, &stack, at, flipped, own).await? {
                Ok(part) => part,
                Err(why) => return Ok(Err(bad(format!("part {at}: {why}")))),
            };
            listed.push(part);
        }
        let parts = Json::Array(listed);
        let mut out = recipe;
        for arg in out.args.values_mut() {
            if super::is_stack_arg(arg) {
                *arg = parts.clone();
            }
        }
        Ok(Ok(out))
    }

    /// Part `at` of `stack` as a filled recipe lists it, or why not in words.
    async fn part<R: Reader>(
        &self,
        reader: &mut R,
        stack: &Stack,
        at: usize,
        flipped: bool,
        own: OwnWrap,
    ) -> Result<Result<Json, String>, StoreError> {
        let Some(spec) = stack.parts().get(at) else {
            return Ok(Err(format!("the stack has {} parts", stack.parts().len())));
        };
        let ty = match read_type_at(
            reader,
            self.project,
            self.document,
            &spec.wall_type,
            self.context,
            self.at,
        )
        .await?
        {
            Ok(ty) => ty,
            Err(why) => return Ok(Err(why)),
        };
        if is_stacked_type(&ty) {
            return Ok(Err(WallError::StackedPart { part: at }.to_string()));
        }
        let assembly = match assembly_of(&ty) {
            Ok(assembly) => assembly,
            Err(e) => return Ok(Err(e.to_string())),
        };
        if !assembly.regions().is_empty() {
            return Ok(Err(format!(
                "part {at}'s type changes its layers up its height, which a stacked wall does not \
                 build yet (job 28.35)"
            )));
        }
        let layers = match stack
            .part_offsets(at, &assembly, flipped)
            .map_err(|e| e.to_string())
            .and_then(|offsets| crate::walls::listed(&assembly, &offsets))
        {
            Ok(layers) => layers,
            Err(why) => return Ok(Err(why)),
        };
        let height = match spec.height {
            PartHeight::Fixed(length) => Json::from(Value::Length(length).stored()),
            PartHeight::Rest => Json::from(super::REST),
        };
        let mut part = json!({
            "type": spec.wall_type.as_str(),
            "height": height,
            "layers": layers,
        });
        if let (Some(wrap), Some(object)) =
            (crate::walls::wrap_arg(&assembly, own), part.as_object_mut())
        {
            object.insert(crate::wall_plan::WRAP.to_owned(), wrap);
        }
        Ok(Ok(part))
    }
}

/// Every record a stacked wall reads beyond its own type and the parameter table, by ID: each of
/// its parts' types, as the document stands `at` that state. None for an element that does not
/// read a stack, or whose type cannot be read: it fails to build, and building it again when its
/// type changes is its own type's row.
///
/// # Errors
/// A [`StoreError`] when the store fails.
pub async fn reads<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
    element: &Element,
    at: At,
) -> Result<BTreeSet<String>, StoreError> {
    let mut read = BTreeSet::new();
    if !super::reads_stack(&element.recipe) {
        return Ok(read);
    }
    let Some(type_id) = type_of(element) else {
        return Ok(read);
    };
    let Ok(context) = read_context_at(reader, project, document, at).await? else {
        return Ok(read);
    };
    let Ok(ty) = read_type_at(reader, project, document, &type_id, &context, at).await? else {
        return Ok(read);
    };
    if let Ok(stack) = stack_of(&ty) {
        read.extend(stack.parts().iter().map(|part| part.wall_type.to_string()));
    }
    Ok(read)
}
