//! The tool contract of the command layer (CON-A8, note A96 "The command layer"; piece A97).
//!
//! A tool of a project's commands is one module of [`crate::cloud`] that implements [`Tool`]: its
//! name, the commands it runs, the generic commands its guard is asked before, its undo rule, its
//! warning rules, its schedule fields, the room bounding default of each category of element it
//! makes (job 6.3b), what of its records is made from a document's profile (job 14.1d), the edits
//! that make its default types in a new model (job 26.1), and the
//! command that deletes each of its records that `element.delete` does not (job 25.1).
//! Each tool is named once, in the ordered `tools!` list in `cloud/mod.rs`, which expands to
//! [`Tools`](crate::cloud::Tools): whether a command is a tool's, whether it is a step of undo,
//! running it behind the guards of the tools that guard it, every tool's undo rule, every
//! tool's warning rules and schedule fields, and how a record is deleted. So the orderer's commands
//! ([`commands`](crate::cloud::commands)), undo ([`undo`](crate::cloud::undo)), the warnings
//! ([`warnings`](crate::cloud::warnings)), the schedules
//! ([`schedules`](crate::cloud::schedules)) and deleting a selection
//! ([`deleting`](crate::cloud::deleting)) name no tool.
//!
//! **Warnings and schedule fields** (note A96, step two). The warnings are worked out from one
//! model, read once for each check ([`construct_warnings::Model`], by
//! [`read_warnings`](crate::cloud::warnings::read_warnings)), and every tool's rules are asked of
//! that same model, so no rule reads the store. A schedule is read against every tool's fields.
//! construct-warnings and construct-schedules keep their own types and tables (`RULES`,
//! `QUANTITIES`, each entry a constant of its own) and are handed the tools' ones.
//!
//! **Adding a tool** adds its module (`cloud/<tool>.rs`, implementing [`Tool`]) and two lines in
//! `cloud/mod.rs`: its `pub mod` line, which Rust needs (it is not made by the macro, because
//! rustfmt does not reach a module declared inside a macro), and its line at the end of the
//! `tools!` list. Nothing else outside the tool changes.
//!
//! **Order.** The list's order is the order the guards are asked in, and the order a command is
//! looked for (no command is two tools', which a test checks, so that order never decides which
//! tool runs it). A refusal's words depend on which guard answers first, so the order is part of
//! the answer, and it is the list's, the same on every run. The undo rules were written in
//! another order than the guards, so a tool gives its undo rule's place itself
//! ([`Tool::UNDO_ORDER`]); two equal places keep the list's order.
//!
//! **Why a list and not registration at link time** (note A96): the commands are generic over the
//! store's transaction, and a generic function cannot be registered as a value without boxing
//! every call behind a type-erased transaction; and a linker's order is no order the golden rules
//! allow in anything compared. A declarative macro of our own is the whole mechanism: it writes
//! out, from the one list, the chains that were written by hand.
//!
//! Depends on kit-store's transaction, kit-ops' edit and kit-sync's outcome only; nothing here
//! reads a clock.

use construct_model::element::Element;
use construct_rooms::Bounding;
use construct_schedules::Quantity;
use construct_warnings::Rule;
use kit_core::Id;
use kit_ops::Edit;
use kit_store::{Reader, StoreError, Txn};
use kit_sync::{Context, Outcome};
use serde_json::{Map, Value};

/// How a record is deleted when `element.delete` does not delete it: by one of its own tool's
/// commands, with its arguments ([`Tool::deletion`]).
#[derive(Clone, Debug, PartialEq)]
pub struct Deletion {
    /// The command, one of the tool's own.
    pub cmd: &'static str,
    /// Its arguments.
    pub args: Value,
}

impl Deletion {
    /// `cmd`, naming `record` by its ID under `key`: `{"<key>": "<ID>"}`.
    #[must_use]
    pub fn by(cmd: &'static str, key: &str, record: &Element) -> Self {
        let mut args = Map::new();
        args.insert(key.to_owned(), Value::String(record.id.to_string()));
        Self {
            cmd,
            args: Value::Object(args),
        }
    }
}

/// A tool of the command layer: its commands, its guard of the generic commands, its undo rule.
///
/// Every hook but [`Tool::apply`] has a default that says nothing, so a tool writes only what it
/// has. A hook is called directly, as the function it calls was, so a store error and a refusal go
/// where they went.
pub trait Tool {
    /// Its name: kebab-case, unique in the list. Other tools name it in their [`Tool::GUARDS`].
    const NAME: &'static str;
    /// The commands it runs, every one behind `model.edit`, in the same access group as an
    /// element's.
    const COMMANDS: &'static [&'static str];
    /// Those of its commands whose applied entries are steps a person can undo
    /// ([`crate::cloud::undo`]): all of them, unless it says otherwise.
    const STEPS: &'static [&'static str] = Self::COMMANDS;
    /// The tools, by [`Tool::NAME`], whose commands its [`Tool::guard`] is asked before: the
    /// generic commands (an element's, a parameter's or a type's, hosting's) that could reach its
    /// own records.
    const GUARDS: &'static [&'static str] = &[];
    /// Where its [`Tool::undo_rules`] are asked among the tools': lowest first, and the list's
    /// order where two are equal.
    const UNDO_ORDER: u16 = u16::MAX;
    /// The warning rules of its records: each finds its kind's warnings in the one model read for
    /// the check, and none reads the store. A kind is one tool's.
    const RULES: &'static [Rule] = &[];
    /// The read-only quantities its elements have, which a schedule of their category can show,
    /// filter on and sort by. A quantity is one tool's.
    const FIELDS: &'static [Quantity] = &[];
    /// The categories of the elements it makes that can bound a room, each with whether its
    /// elements bound rooms unless they or their type say otherwise (construct-rooms' `bounding`,
    /// job 6.3b). A category is one tool's. Rooms are found among what bounds by these defaults,
    /// handed to every reader of rooms as [`Tools::bounds`](crate::cloud::Tools::bounds).
    const ROOM_BOUNDING: &'static [Bounding] = &[];

    /// Turns one of its commands into the command it stands for, which then runs as itself, behind
    /// its own tool's guards (a schedule's cell is the element's own command): `None` when the
    /// command runs as it is. The inner error is the refusal.
    ///
    /// # Errors
    ///
    /// A store error.
    fn translate<T: Txn>(
        txn: &mut T,
        project: &Id,
        edit: &Edit,
    ) -> impl Future<Output = Result<Option<Result<Edit, String>>, StoreError>> + Send {
        let _ = (txn, project, edit);
        async { Ok(None) }
    }

    /// Runs one of its commands.
    ///
    /// # Errors
    ///
    /// A store error; a command that cannot be made is the outcome's error instead.
    fn apply<T: Txn>(
        txn: &mut T,
        project: &Id,
        context: &Context<'_>,
        edit: &Edit,
        claim_ms: u64,
    ) -> impl Future<Output = Result<Outcome, StoreError>> + Send;

    /// The edits that make its default types in a new model, each a command of its own with its
    /// arguments, in their order: what a starter template that names this tool sends (job 26.1).
    /// None, unless a tool says otherwise.
    ///
    /// # Errors
    ///
    /// Its fixed data that can't be read, in its words.
    fn starters() -> Result<Vec<(&'static str, serde_json::Value)>, String> {
        Ok(vec![])
    }

    /// Refuses a command of a tool it guards ([`Tool::GUARDS`]) that would go behind its own
    /// commands, naming the command to use. The inner error is the refusal.
    ///
    /// # Errors
    ///
    /// A store error.
    fn guard<T: Txn>(
        txn: &mut T,
        project: &Id,
        edit: &Edit,
    ) -> impl Future<Output = Result<Result<(), String>, StoreError>> + Send {
        let _ = (txn, project, edit);
        async { Ok(Ok(())) }
    }

    /// Turns back an undo or a redo that would leave its records inconsistent, asked once it has
    /// written `written` and deleted the pieces `deleted` in `document`; `whole` when it wrote a
    /// type or the parameter table. The inner error is the refusal, without the undo's own
    /// opening words.
    ///
    /// # Errors
    ///
    /// A store error.
    fn undo_rules<T: Txn>(
        txn: &mut T,
        project: &Id,
        document: &Id,
        written: &[Element],
        deleted: &[Id],
        whole: bool,
    ) -> impl Future<Output = Result<Result<(), String>, StoreError>> + Send {
        let _ = (txn, project, document, written, deleted, whole);
        async { Ok(Ok(())) }
    }

    /// What of its records is made from the document's profile `profile` (job 14.1d), each in
    /// words, so the page shows where a profile is used before it is changed or taken out; with
    /// `instead`, each such record made from the profile `instead` in its place, which
    /// `profile.delete` writes as the profile goes. Nothing for a tool whose records are made from
    /// no profile, so the profile tool names none. The inner error is why its records cannot be
    /// read.
    ///
    /// # Errors
    ///
    /// A store error.
    fn made_from_profile<R: Reader>(
        reader: &mut R,
        project: &Id,
        document: &Id,
        profile: &Id,
        instead: Option<&Id>,
    ) -> impl Future<Output = Result<Result<Vec<MadeFrom>, String>, StoreError>> + Send {
        let _ = (reader, project, document, profile, instead);
        async { Ok(Ok(Vec::new())) }
    }

    /// How a record is deleted when it is one of its own that a command of its own deletes and
    /// `element.delete` does not (its guard refuses that, naming the command): that command and
    /// its arguments. `None` for every other record. `modify.delete` asks the tools in the list's
    /// order ([`crate::cloud::deleting`]) and deletes a record no tool answers for with
    /// `element.delete`, so a new kind is deleted with a selection once its tool answers here.
    #[must_use]
    fn deletion(_record: &Element) -> Option<Deletion> {
        None
    }
}

/// One record a tool makes from a document's profile ([`Tool::made_from_profile`]).
#[derive(Clone, Debug, PartialEq)]
pub struct MadeFrom {
    /// What it is and where in it the profile is, in words.
    pub words: String,
    /// The record made from the other profile in its place, when one was asked for.
    pub instead: Option<Element>,
}

/// What the list says of one tool, as data: for the checks on the list, and for what reads the
/// tools without running them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Listed {
    /// [`Tool::NAME`].
    pub name: &'static str,
    /// [`Tool::COMMANDS`].
    pub commands: &'static [&'static str],
    /// [`Tool::STEPS`].
    pub steps: &'static [&'static str],
    /// [`Tool::GUARDS`].
    pub guards: &'static [&'static str],
    /// [`Tool::UNDO_ORDER`].
    pub undo_order: u16,
}

/// The one list of the command layer's tools, in order: `module::Type` for each, where the type
/// implements [`Tool`]. Expands to `Tools`, whose functions are the dispatch the list implies.
macro_rules! tools {
    ($($module:ident :: $tool:ident),+ $(,)?) => {
        /// Every tool of the command layer, in the order of the list in `cloud/mod.rs`
        /// ([`tool`](crate::cloud::tool)).
        pub struct Tools;

        impl Tools {
            /// Every tool, in the list's order.
            pub const LISTED: &'static [$crate::cloud::tool::Listed] = &[$(
                $crate::cloud::tool::Listed {
                    name: <$module::$tool as $crate::cloud::tool::Tool>::NAME,
                    commands: <$module::$tool as $crate::cloud::tool::Tool>::COMMANDS,
                    steps: <$module::$tool as $crate::cloud::tool::Tool>::STEPS,
                    guards: <$module::$tool as $crate::cloud::tool::Tool>::GUARDS,
                    undo_order: <$module::$tool as $crate::cloud::tool::Tool>::UNDO_ORDER,
                },
            )+];

            /// Every tool's warning rules, by its name, in the list's order.
            pub const RULES: &'static [(&'static str, &'static [::construct_warnings::Rule])] = &[$(
                (
                    <$module::$tool as $crate::cloud::tool::Tool>::NAME,
                    <$module::$tool as $crate::cloud::tool::Tool>::RULES,
                ),
            )+];

            /// Every tool's schedule fields, by its name, in the list's order.
            pub const FIELDS: &'static [(&'static str, &'static [::construct_schedules::Quantity])] = &[$(
                (
                    <$module::$tool as $crate::cloud::tool::Tool>::NAME,
                    <$module::$tool as $crate::cloud::tool::Tool>::FIELDS,
                ),
            )+];

            /// Every tool's room bounding defaults, by its name, in the list's order.
            pub const ROOM_BOUNDING: &'static [(&'static str, &'static [::construct_rooms::Bounding])] = &[$(
                (
                    <$module::$tool as $crate::cloud::tool::Tool>::NAME,
                    <$module::$tool as $crate::cloud::tool::Tool>::ROOM_BOUNDING,
                ),
            )+];

            /// Every tool's room bounding defaults, as every reader of rooms is handed them.
            #[must_use]
            pub const fn bounds() -> ::construct_rooms::Bounds {
                ::construct_rooms::Bounds::new(Self::ROOM_BOUNDING)
            }

            /// Every tool's warning rules, one after another in the list's order.
            pub fn rules() -> impl Iterator<Item = &'static ::construct_warnings::Rule> {
                Self::RULES.iter().flat_map(|(_, rules)| rules.iter())
            }

            /// Every tool's schedule fields, one after another in the list's order.
            #[must_use]
            pub fn fields() -> Vec<::construct_schedules::Quantity> {
                Self::FIELDS
                    .iter()
                    .flat_map(|(_, fields)| fields.iter().copied())
                    .collect()
            }

            /// The edits that make the default types of the tool of this name in a new model
            /// ([`Tool::starters`]); `None` when no tool has that name.
            ///
            /// [`Tool::starters`]: crate::cloud::tool::Tool::starters
            #[must_use]
            pub fn starters(name: &str) -> Option<Result<Vec<(&'static str, ::serde_json::Value)>, String>> {
                $(
                    if <$module::$tool as $crate::cloud::tool::Tool>::NAME == name {
                        return Some(<$module::$tool as $crate::cloud::tool::Tool>::starters());
                    }
                )+
                None
            }

            /// Whether a tool runs this command.
            #[must_use]
            pub fn is_command(cmd: &str) -> bool {
                Self::LISTED.iter().any(|tool| tool.commands.contains(&cmd))
            }

            /// Whether an applied entry of this command is a step a person can undo.
            #[must_use]
            pub fn is_step(cmd: &str) -> bool {
                Self::LISTED.iter().any(|tool| tool.steps.contains(&cmd))
            }

            /// How `record` is deleted: the first answer of a tool's
            /// [`Tool::deletion`](crate::cloud::tool::Tool::deletion), in the list's order;
            /// `None` when no tool answers, and `element.delete` deletes it.
            #[must_use]
            pub fn deletion(
                record: &::construct_model::element::Element,
            ) -> Option<$crate::cloud::tool::Deletion> {
                $(
                    if let Some(found) =
                        <$module::$tool as $crate::cloud::tool::Tool>::deletion(record)
                    {
                        return Some(found);
                    }
                )+
                None
            }

            /// The command a tool's command stands for ([`Tool::translate`]), from the tool whose
            /// command it is; `None` when it runs as it is, or is no tool's.
            ///
            /// [`Tool::translate`]: crate::cloud::tool::Tool::translate
            ///
            /// # Errors
            ///
            /// A store error.
            pub async fn translate<T: ::kit_store::Txn>(
                txn: &mut T,
                project: &::kit_core::Id,
                edit: &::kit_ops::Edit,
            ) -> Result<Option<Result<::kit_ops::Edit, String>>, ::kit_store::StoreError> {
                let cmd = edit.cmd.as_str();
                $(
                    if <$module::$tool as $crate::cloud::tool::Tool>::COMMANDS.contains(&cmd) {
                        return <$module::$tool as $crate::cloud::tool::Tool>::translate(txn, project, edit)
                            .await;
                    }
                )+
                Ok(None)
            }

            /// Runs the command with the tool whose command it is, behind the guards of the
            /// tools that guard that tool; `None` when it is no tool's.
            ///
            /// # Errors
            ///
            /// A store error; a command that cannot be made is the outcome's error instead.
            pub async fn apply<T: ::kit_store::Txn>(
                txn: &mut T,
                project: &::kit_core::Id,
                context: &::kit_sync::Context<'_>,
                edit: &::kit_ops::Edit,
                claim_ms: u64,
            ) -> Result<Option<::kit_sync::Outcome>, ::kit_store::StoreError> {
                let cmd = edit.cmd.as_str();
                $(
                    if <$module::$tool as $crate::cloud::tool::Tool>::COMMANDS.contains(&cmd) {
                        return Self::run::<$module::$tool, T>(txn, project, context, edit, claim_ms)
                            .await
                            .map(Some);
                    }
                )+
                Ok(None)
            }

            /// Runs the command with `U`, behind the guards of the tools that guard it.
            ///
            /// # Errors
            ///
            /// A store error; a command that cannot be made is the outcome's error instead.
            pub async fn run<U: $crate::cloud::tool::Tool, T: ::kit_store::Txn>(
                txn: &mut T,
                project: &::kit_core::Id,
                context: &::kit_sync::Context<'_>,
                edit: &::kit_ops::Edit,
                claim_ms: u64,
            ) -> Result<::kit_sync::Outcome, ::kit_store::StoreError> {
                if let Err(refused) = Self::guard(U::NAME, txn, project, edit).await? {
                    return Ok(Err(refused));
                }
                U::apply(txn, project, context, edit, claim_ms).await
            }

            /// Asks the guard of every tool that guards the tool named `of`, in the list's order;
            /// the first refusal is the answer.
            ///
            /// # Errors
            ///
            /// A store error.
            pub async fn guard<T: ::kit_store::Txn>(
                of: &str,
                txn: &mut T,
                project: &::kit_core::Id,
                edit: &::kit_ops::Edit,
            ) -> Result<Result<(), String>, ::kit_store::StoreError> {
                $(
                    if <$module::$tool as $crate::cloud::tool::Tool>::GUARDS.contains(&of) {
                        if let Err(refused) =
                            <$module::$tool as $crate::cloud::tool::Tool>::guard(txn, project, edit)
                                .await?
                        {
                            return Ok(Err(refused));
                        }
                    }
                )+
                Ok(Ok(()))
            }

            /// Asks every tool's undo rules, in the order of their [`UNDO_ORDER`] (the list's
            /// where two are equal); the first refusal is the answer.
            ///
            /// [`UNDO_ORDER`]: crate::cloud::tool::Tool::UNDO_ORDER
            ///
            /// # Errors
            ///
            /// A store error.
            pub async fn undo_rules<T: ::kit_store::Txn>(
                txn: &mut T,
                project: &::kit_core::Id,
                document: &::kit_core::Id,
                written: &[::construct_model::element::Element],
                deleted: &[::kit_core::Id],
                whole: bool,
            ) -> Result<Result<(), String>, ::kit_store::StoreError> {
                let mut order: Vec<&$crate::cloud::tool::Listed> = Self::LISTED.iter().collect();
                // A stable sort: two equal places keep the list's order.
                order.sort_by_key(|tool| tool.undo_order);
                for listed in order {
                    $(
                        if listed.name == <$module::$tool as $crate::cloud::tool::Tool>::NAME {
                            if let Err(why) =
                                <$module::$tool as $crate::cloud::tool::Tool>::undo_rules(
                                    txn, project, document, written, deleted, whole,
                                )
                                .await?
                            {
                                return Ok(Err(why));
                            }
                        }
                    )+
                }
                Ok(Ok(()))
            }

            /// What every tool makes from the document's profile `profile`, in the list's order
            /// ([`Tool::made_from_profile`]); the first refusal is the answer.
            ///
            /// [`Tool::made_from_profile`]: crate::cloud::tool::Tool::made_from_profile
            ///
            /// # Errors
            ///
            /// A store error.
            pub async fn made_from_profile<R: ::kit_store::Reader>(
                reader: &mut R,
                project: &::kit_core::Id,
                document: &::kit_core::Id,
                profile: &::kit_core::Id,
                instead: Option<&::kit_core::Id>,
            ) -> Result<Result<Vec<$crate::cloud::tool::MadeFrom>, String>, ::kit_store::StoreError> {
                let mut all = Vec::new();
                $(
                    match <$module::$tool as $crate::cloud::tool::Tool>::made_from_profile(
                        reader, project, document, profile, instead,
                    )
                    .await?
                    {
                        Ok(made) => all.extend(made),
                        Err(why) => return Ok(Err(why)),
                    }
                )+
                Ok(Ok(all))
            }
        }
    };
}

pub(crate) use tools;

#[cfg(test)]
mod tests {
    use crate::cloud::Tools;
    use std::collections::BTreeSet;

    /// The names of the tools that guard the tool named `of`, in the order their guards are asked.
    fn guarding(of: &str) -> Vec<&'static str> {
        Tools::LISTED
            .iter()
            .filter(|tool| tool.guards.contains(&of))
            .map(|tool| tool.name)
            .collect()
    }

    /// `names` with only those of `known` left, in their order.
    fn only<'a>(names: &[&'a str], known: &[&str]) -> Vec<&'a str> {
        names
            .iter()
            .copied()
            .filter(|name| known.contains(name))
            .collect()
    }

    #[test]
    fn every_name_is_kebab_case_and_one_tools() {
        let mut seen = BTreeSet::new();
        for tool in Tools::LISTED {
            assert!(
                !tool.name.is_empty()
                    && !tool.name.starts_with('-')
                    && !tool.name.ends_with('-')
                    && tool
                        .name
                        .chars()
                        .all(|c| c.is_ascii_lowercase() || c == '-'),
                "{} is not kebab-case",
                tool.name
            );
            assert!(seen.insert(tool.name), "two tools are named {}", tool.name);
        }
    }

    /// So the list's order never decides which tool runs a command.
    #[test]
    fn no_command_is_two_tools() {
        let mut seen = BTreeSet::new();
        for tool in Tools::LISTED {
            assert!(!tool.commands.is_empty(), "{} runs no command", tool.name);
            for cmd in tool.commands {
                assert!(seen.insert(*cmd), "{cmd} is two tools' command");
            }
        }
    }

    #[test]
    fn every_step_is_its_tools_command() {
        for tool in Tools::LISTED {
            for step in tool.steps {
                assert!(
                    tool.commands.contains(step),
                    "{step} is a step of {} but not its command",
                    tool.name
                );
            }
        }
    }

    #[test]
    fn every_guarded_tool_is_listed() {
        for tool in Tools::LISTED {
            for of in tool.guards {
                assert!(
                    Tools::LISTED.iter().any(|other| other.name == *of),
                    "{} guards {of}, which is not listed",
                    tool.name
                );
            }
        }
    }

    /// The chains the list replaced (piece A97) were written by hand in these orders; the tools
    /// that were in them are still asked in them, so no refusal's words changed. A tool added
    /// since may come anywhere.
    #[test]
    fn the_chains_keep_the_order_they_were_written_in() {
        let element = [
            "view",
            "schedule",
            "dimension",
            "sheet",
            "family",
            "opening",
            "hosting",
            "room",
            "floor",
            "wall",
            "roof",
            "stair",
            "curtain-wall",
        ];
        assert_eq!(only(&guarding("element"), &element), element);
        let parameter = ["floor", "wall", "roof", "curtain-wall"];
        assert_eq!(only(&guarding("parameter"), &parameter), parameter);
        let hosting = ["family", "opening", "curtain-wall"];
        assert_eq!(only(&guarding("hosting"), &hosting), hosting);

        let mut undo: Vec<_> = Tools::LISTED
            .iter()
            .filter(|tool| tool.undo_order != u16::MAX)
            .collect();
        undo.sort_by_key(|tool| tool.undo_order);
        let undo: Vec<&str> = undo.iter().map(|tool| tool.name).collect();
        let written = [
            "hosting",
            "family-loading",
            "level",
            "view",
            "schedule",
            "sheet",
            "dimension",
        ];
        assert_eq!(only(&undo, &written), written);
    }

    /// The generic commands and the steps, as they were before the list.
    #[test]
    fn the_commands_and_steps_are_the_tools() {
        for cmd in [
            "element.create",
            "element.claim",
            "element.release",
            "parameter.bind",
            "type.create",
            "element.param",
            "edit.undo",
            "edit.redo",
            "hosted.place",
            "family.load",
            "family.place",
        ] {
            assert!(Tools::is_command(cmd), "{cmd}");
        }
        for cmd in [
            "document.checkpoint",
            "model.add",
            "link.add",
            "element.other",
        ] {
            assert!(!Tools::is_command(cmd), "{cmd}");
        }
        for cmd in ["element.claim", "element.release", "document.checkpoint"] {
            assert!(!Tools::is_step(cmd), "{cmd}");
        }
        for cmd in ["element.move", "edit.undo", "family.reload", "type.set"] {
            assert!(Tools::is_step(cmd), "{cmd}");
        }
    }

    /// Every kind construct-warnings finds is one tool's rule, and no kind is two tools', so the
    /// tools' rules give the list `warnings` gave.
    #[test]
    fn every_warning_kind_is_one_tools() {
        let mut seen = BTreeSet::new();
        for (tool, rules) in Tools::RULES {
            for rule in *rules {
                assert!(
                    seen.insert(rule.kind),
                    "{tool} registers {}, which another tool does",
                    rule.kind
                );
            }
        }
        for rule in &construct_warnings::RULES {
            assert!(seen.contains(rule.kind), "no tool registers {}", rule.kind);
        }
    }

    /// No category's room bounding is two tools' (job 6.3b), and the defaults are the owner's:
    /// walls, curtain walls, floors and roofs bound rooms, columns and placed families do not.
    #[test]
    fn each_categorys_room_bounding_is_one_tools_and_as_the_owner_set() {
        use construct_categories as c;
        let bounds = Tools::bounds();
        assert_eq!(
            bounds.twice(),
            None,
            "a category's room bounding is two tools'"
        );
        for (category, default) in [
            (c::WALLS, true),
            (c::CURTAIN_WALLS, true),
            (c::FLOORS, true),
            (c::ROOFS, true),
            (c::COLUMNS, false),
            (c::DOORS, false),
            (c::WINDOWS, false),
            (c::GENERIC_MODELS, false),
        ] {
            assert_eq!(bounds.default_of(category), Some(default), "{category:?}");
        }
        for category in [c::ROOMS, c::LEVELS, c::GRIDS, c::STAIRS, c::RAILINGS] {
            assert_eq!(bounds.default_of(category), None, "{category:?}");
        }
        let declared: Vec<&str> = bounds.declared().map(|(tool, _)| tool).collect();
        for tool in &declared {
            assert!(
                Tools::LISTED.iter().any(|listed| listed.name == *tool),
                "{tool}"
            );
        }
    }

    /// Every quantity construct-schedules defines is one tool's field, and none is two tools'.
    #[test]
    fn every_quantity_is_one_tools() {
        let mut seen = BTreeSet::new();
        for (tool, fields) in Tools::FIELDS {
            for field in *fields {
                assert!(
                    seen.insert(field.id),
                    "{tool} registers {}, which another tool does",
                    field.id
                );
            }
        }
        for quantity in &construct_schedules::QUANTITIES {
            assert!(
                seen.contains(quantity.id),
                "no tool registers {}",
                quantity.id
            );
        }
    }

    /// A category's quantities are offered in their order ([`fields_of`]), so the tools give
    /// each category's in the order construct-schedules' table gave them.
    ///
    /// [`fields_of`]: construct_schedules::Basis::fields_of
    #[test]
    fn each_categorys_quantities_keep_their_order() {
        let fields = Tools::fields();
        for quantity in &construct_schedules::QUANTITIES {
            let ours: Vec<&str> = fields
                .iter()
                .filter(|field| field.category == quantity.category)
                .map(|field| field.id)
                .collect();
            let table: Vec<&str> = construct_schedules::QUANTITIES
                .iter()
                .filter(|q| q.category == quantity.category)
                .map(|q| q.id)
                .collect();
            assert_eq!(only(&ours, &table), table);
        }
    }
}
