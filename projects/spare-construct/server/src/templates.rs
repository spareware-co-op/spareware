//! Starter templates for a new model (plan job 26.1): each a file of its own in the library's
//! `templates` folder, built into the server, so a new template is a new file and nothing else
//! (library/README.md says what one holds). A template's steps are edits of the new model, sent
//! through its log in the maker's name by `crate::models`, so a template's levels, views and types
//! are edits someone made, as any other.

use construct_api::cloud::Tools;
use include_dir::{Dir, include_dir};
use serde::Deserialize;
use serde_json::{Value, json};

static TEMPLATES: Dir<'_> = include_dir!("$CARGO_MANIFEST_DIR/../library/templates");

/// One starter template, as its file holds it.
#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct Template {
    /// What the page calls it.
    pub name: String,
    /// A sentence the page shows under its name.
    pub about: String,
    /// Where it sits in the list, lowest first.
    pub order: u32,
    /// The edits a model made from it starts with, in order.
    pub steps: Vec<Step>,
}

/// One step of a template.
#[derive(Deserialize, Debug)]
#[serde(untagged)]
pub enum Step {
    /// One edit, as the page or the seed sends it.
    Edit {
        /// Its command.
        cmd: String,
        /// Its arguments.
        args: Value,
    },
    /// The default types of the tool of this name ([`Tools::starters`]).
    Starters {
        /// The tool's name.
        starters: String,
    },
}

/// Every template, by ID (its file's name without `.json`), in their order, then by ID.
///
/// # Errors
///
/// A file that isn't a template, in words that name it.
pub fn all() -> Result<Vec<(String, Template)>, String> {
    let mut found = Vec::new();
    for file in TEMPLATES.files() {
        let path = file.path();
        let Some(id) = path
            .extension()
            .filter(|extension| *extension == "json")
            .and(path.file_stem())
            .and_then(|stem| stem.to_str())
        else {
            continue;
        };
        let template: Template = serde_json::from_slice(file.contents())
            .map_err(|e| format!("The starter template {id} can't be read: {e}"))?;
        found.push((id.to_owned(), template));
    }
    found.sort_by(|(a, x), (b, y)| (x.order, a).cmp(&(y.order, b)));
    Ok(found)
}

/// The templates as the page lists them: `[{id, name, about}]`, in their order.
///
/// # Errors
///
/// As [`all`].
pub fn listed() -> Result<Value, String> {
    Ok(Value::Array(
        all()?
            .into_iter()
            .map(|(id, template)| json!({ "id": id, "name": template.name, "about": template.about }))
            .collect(),
    ))
}

/// The edits a model made from the template `id` starts with, each a command and its arguments,
/// in order; `None` when there is no such template.
///
/// # Errors
///
/// As [`all`], or a step naming a tool there isn't, or whose defaults can't be read.
pub fn edits(id: &str) -> Result<Option<Vec<(String, Value)>>, String> {
    let Some((_, template)) = all()?.into_iter().find(|(found, _)| found == id) else {
        return Ok(None);
    };
    let mut edits = Vec::new();
    for step in template.steps {
        match step {
            Step::Edit { cmd, args } => edits.push((cmd, args)),
            Step::Starters { starters } => {
                let made = Tools::starters(&starters).ok_or_else(|| {
                    format!("The starter template {id} names no tool {starters}.")
                })??;
                edits.extend(made.into_iter().map(|(cmd, args)| (cmd.to_owned(), args)));
            }
        }
    }
    Ok(Some(edits))
}

/// What the edits of a template claimed, which its maker lets go once they are all made, so a
/// teammate isn't turned back by the template's claims: what each `<kind>.create` makes (its
/// `<kind>` argument, `type` for a `<kind>.type.create`), and the parameter table when a type grew
/// it.
#[must_use]
pub fn claimed(edits: &[(String, Value)]) -> Vec<Value> {
    let mut pieces = Vec::new();
    for (cmd, args) in edits {
        let key = if cmd.ends_with(".type.create") {
            "type"
        } else if let Some(kind) = cmd.strip_suffix(".create") {
            kind
        } else {
            continue;
        };
        if let Some(piece) = args.get(key)
            && !pieces.contains(piece)
        {
            pieces.push(piece.clone());
        }
    }
    if edits.iter().any(|(cmd, _)| cmd.ends_with(".type.create")) {
        pieces.push(json!(construct_regen::parameters::TABLE_ID));
    }
    pieces
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The IDs of the folder's template files, read from the folder itself, in their order, then
    /// by ID: a template added is a file added, and nothing here changes for it.
    fn in_the_folder() -> Vec<String> {
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../library/templates");
        let mut found: Vec<(u64, String)> = std::fs::read_dir(folder)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| {
                path.extension()
                    .is_some_and(|extension| extension == "json")
            })
            .map(|path| {
                let text = std::fs::read_to_string(&path).unwrap();
                let template: Value = serde_json::from_str(&text).unwrap();
                let id = path.file_stem().unwrap().to_str().unwrap().to_owned();
                (template["order"].as_u64().unwrap(), id)
            })
            .collect();
        found.sort();
        found.into_iter().map(|(_, id)| id).collect()
    }

    #[test]
    fn every_template_reads_and_they_list_in_their_order() {
        let all = all().unwrap();
        let ids: Vec<&str> = all.iter().map(|(id, _)| id.as_str()).collect();
        assert_eq!(ids, in_the_folder());
        for id in ["architectural", "none"] {
            assert!(ids.contains(&id), "{id}: {ids:?}");
        }
        let listed = listed().unwrap();
        let listed = listed.as_array().unwrap();
        let listed_ids: Vec<&str> = listed
            .iter()
            .map(|template| template["id"].as_str().unwrap())
            .collect();
        assert_eq!(listed_ids, ids);
        let by_id = |id: &str| listed.iter().find(|template| template["id"] == id).unwrap();
        assert_eq!(by_id("architectural")["name"], "Architectural");
        assert!(
            by_id("none")["about"]
                .as_str()
                .unwrap()
                .starts_with("An empty model")
        );
    }

    #[test]
    fn a_templates_edits_are_its_steps_with_a_tools_starters_in_their_place() {
        let made = edits("architectural").unwrap().unwrap();
        let walls = construct_api::cloud::walls::default_type_args().unwrap();
        assert_eq!(made[7..].len(), walls.len());
        assert_eq!(made[0].0, "level.create");
        assert_eq!(made[1].1["elevation"], "3000 mm");
        assert_eq!(made[6].1["kind"], "three_d");
        for (made, args) in made[7..].iter().zip(&walls) {
            assert_eq!(made, &("wall.type.create".to_owned(), args.clone()));
        }
        assert_eq!(edits("none").unwrap().unwrap(), Vec::new());
        assert!(edits("nothing-of-the-kind").unwrap().is_none());
    }

    #[test]
    fn what_a_template_claimed_is_each_piece_it_made_and_the_table_its_types_grew() {
        let edits = vec![
            (
                "level.create".to_owned(),
                json!({ "level": "1", "name": "Level 1" }),
            ),
            (
                "view.create".to_owned(),
                json!({ "view": "VP-1", "level": "1" }),
            ),
            ("wall.type.create".to_owned(), json!({ "type": "WT-1" })),
            ("level.create".to_owned(), json!({ "level": "1" })),
            ("level.rename".to_owned(), json!({ "level": "2" })),
        ];
        assert_eq!(
            claimed(&edits),
            [
                json!("1"),
                json!("VP-1"),
                json!("WT-1"),
                json!(construct_regen::parameters::TABLE_ID),
            ]
        );
        assert_eq!(claimed(&edits[..2]), [json!("1"), json!("VP-1")]);
        // A view names its level too; what it made is the view.
        assert_eq!(claimed(&edits[1..2]), [json!("VP-1")]);
    }
}
