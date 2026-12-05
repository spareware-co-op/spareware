// Who may do what. Nothing is allowed unless a rule here says so.
// The rows in the store say who belongs to which hub, project and team; these rules never name a
// person.

// Administrators change the directory.
permit (principal, action == Spare::Action::"directory.edit", resource)
when { principal.admin };

// Only the server records a checkpoint: the bodies it regenerated, for browsers to compare.
permit (principal, action == Spare::Action::"document.checkpoint", resource)
when { principal.admin };

// Someone signing in for the first time binds their login to their own person, and no other.
permit (principal, action == Spare::Action::"login.bind", resource)
when { principal == resource };

// A hub opens for its users and its external users.
permit (principal, action == Spare::Action::"hub.open", resource)
when { principal in resource };

// A project opens only for the people added to it, and for nobody while it is in the bin. Nothing in
// a project in the bin opens either: every rule below that reaches into a project says so.
permit (principal, action == Spare::Action::"project.open", resource)
when { principal in resource && !resource.binned };

// A team's WIP folder and its bin open only for that team.
permit (principal, action == Spare::Action::"folder.open", resource)
when {
  (resource.kind == "wip" || resource.kind == "bin") &&
  principal in resource.team &&
  !resource.team.project.binned
};

// Shared and Consumed folders open for everyone on the project.
permit (principal, action == Spare::Action::"folder.open", resource)
when {
  (resource.kind == "shared" || resource.kind == "consumed") &&
  principal in resource.team.project &&
  !resource.team.project.binned
};

// A model lives in a WIP folder, so only its team reads it, edits it, links into it or puts it in
// the bin. A model in the bin is none of these until its team restores it.
permit (
  principal,
  action in [
    Spare::Action::"model.read",
    Spare::Action::"model.edit",
    Spare::Action::"model.link",
    Spare::Action::"model.delete"
  ],
  resource
)
when {
  resource.folder.kind == "wip" &&
  principal in resource.folder.team &&
  !resource.folder.team.project.binned
};

// Its team takes a model back out of the bin.
permit (principal, action == Spare::Action::"model.restore", resource)
when {
  resource.folder.kind == "bin" &&
  principal in resource.folder.team &&
  !resource.folder.team.project.binned
};

// A team adds models, publishes to its own Shared folder, and takes packages into its own
// Consumed folder.
permit (
  principal,
  action in [
    Spare::Action::"model.add",
    Spare::Action::"package.publish",
    Spare::Action::"package.consume"
  ],
  resource
)
when { principal in resource && !resource.project.binned };

// A package in a Shared or Consumed folder reads like the folder it sits in.
permit (principal, action == Spare::Action::"package.read", resource)
when {
  (resource.folder.kind == "shared" || resource.folder.kind == "consumed") &&
  principal in resource.folder.team.project &&
  !resource.folder.team.project.binned
};

// A team bridges its own shared package to another hub only if both hubs permit each other.
permit (principal, action == Spare::Action::"package.bridge", resource)
when {
  principal in resource.folder.team &&
  !resource.folder.team.project.binned &&
  resource.folder.kind == "shared" &&
  context.to_hub in resource.folder.team.project.hub.permits &&
  resource.folder.team.project.hub in context.to_hub.permits
};
