//! The web layer: pages and the JSON API, nothing else. Each handler turns a request into one
//! call on [`Service`], which holds every rule. There is no store in reach here.

use crate::service::{FilledView, Refusal, Service, View};
use crate::settings::Settings;
use crate::ws;
use axum::extract::{FromRequestParts, Path, Query, State};
use axum::http::request::Parts;
use axum::http::{StatusCode, header};
use axum::response::{Html, IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use axum_extra::extract::CookieJar;
use axum_extra::extract::cookie::{Cookie, SameSite};
use construct_model::rows::LinkKind;
use include_dir::{Dir, include_dir};
use kit_accounts::SignInError;
use kit_core::Id;
use kit_store::{FileStore, Kv};
use kit_store_tikv::{Files, Tikv};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::{Arc, LazyLock};

/// What every handler reaches: the service and the settings.
pub struct App {
    /// Every rule, and the only way to the store.
    pub service: Service<Tikv, Files>,
    /// The server's settings.
    pub settings: Settings,
}

/// The app, shared between handlers.
pub type Shared = Arc<App>;

const COOKIE: &str = "spare_session";
const SESSION_DAYS: i64 = 14;

/// A refusal, answered as an HTTP status and a message a person can read.
pub struct ApiError(pub Refusal);

impl<E: Into<Refusal>> From<E> for ApiError {
    fn from(e: E) -> Self {
        Self(e.into())
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let status = match &self.0 {
            Refusal::SignIn => StatusCode::UNAUTHORIZED,
            Refusal::Refused(_) => StatusCode::FORBIDDEN,
            Refusal::NotFound => StatusCode::NOT_FOUND,
            Refusal::Bad(_) => StatusCode::BAD_REQUEST,
            Refusal::Failed(e) => {
                tracing::error!("{e}");
                StatusCode::INTERNAL_SERVER_ERROR
            }
        };
        let message = match self.0 {
            Refusal::Failed(_) => "Something went wrong.".to_owned(),
            refusal => refusal.to_string(),
        };
        (status, Json(json!({ "error": message }))).into_response()
    }
}

/// Reads an ID from a web address. Anything else can't name anything, so it isn't found.
///
/// # Errors
///
/// Not found, when the text isn't an ID.
pub fn id(text: &str) -> Result<Id, ApiError> {
    Id::parse(text).map_err(|_| ApiError(Refusal::NotFound))
}

/// The signed-in person. Any handler that takes this refuses everyone else.
pub struct Me(pub Id);

impl FromRequestParts<Shared> for Me {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, app: &Shared) -> Result<Self, ApiError> {
        signed_in(&parts.headers, &app.service).await.map(Me)
    }
}

/// Who a request is from, by its session cookie.
async fn signed_in<K: Kv, F: FileStore>(
    headers: &axum::http::HeaderMap,
    service: &Service<K, F>,
) -> Result<Id, ApiError> {
    let jar = CookieJar::from_headers(headers);
    let cookie = jar.get(COOKIE).ok_or(ApiError(Refusal::SignIn))?;
    let person = service
        .accounts
        .session(cookie.value())
        .await?
        .ok_or(ApiError(Refusal::SignIn))?;
    // The request's lines carry the account, so a person's report finds only their own.
    tracing::Span::current().record("person", person.as_str());
    Ok(person)
}

/// What a set of routes needs of the app it is mounted on: the service, whatever store is behind
/// it. The server's routes are over [`Shared`], which is the TiKV one; a set of routes written
/// over this runs over a test's in-memory store as well, so its wiring can be tested without TiKV
/// (`version_routes` is the first).
pub trait Served: Clone + Send + Sync + 'static {
    /// The store.
    type K: Kv;
    /// The file store.
    type F: FileStore;
    /// The service every handler calls.
    fn service(&self) -> &Service<Self::K, Self::F>;
}

impl Served for Shared {
    type K = Tikv;
    type F = Files;

    fn service(&self) -> &Service<Tikv, Files> {
        &self.service
    }
}

/// The signed-in person, as [`Me`] is, over any app ([`Served`]).
pub struct Who(pub Id);

impl<S: Served> FromRequestParts<S> for Who {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, app: &S) -> Result<Self, ApiError> {
        signed_in(&parts.headers, app.service()).await.map(Who)
    }
}

/// The routes that list a model's types of the layered kinds, for the page's tools.
fn type_routes() -> Router<Shared> {
    Router::new()
        .route(
            "/api/projects/{project}/models/{model}/wall-types",
            get(wall_types),
        )
        .route(
            "/api/projects/{project}/models/{model}/floor-types",
            get(floor_types),
        )
        .route(
            "/api/projects/{project}/models/{model}/ceiling-types",
            get(ceiling_types),
        )
        .route(
            "/api/projects/{project}/models/{model}/roof-types",
            get(roof_types),
        )
        .route(
            "/api/projects/{project}/models/{model}/columns",
            get(columns),
        )
        .route(
            "/api/projects/{project}/models/{model}/curtain-types",
            get(curtain_types),
        )
}

/// Every page and API route, each a handler over the app, each request with its ID
/// ([`crate::recent`]).
pub fn routes(app: Shared) -> Router {
    crate::recent::with_request_ids(all_routes(app))
}

#[allow(clippy::too_many_lines, reason = "one entry per route")]
fn all_routes(app: Shared) -> Router {
    Router::new()
        .route("/", get(page))
        .route("/connect.js", get(connect_script))
        .route("/core/{*file}", get(core_module))
        .route("/tools/{*file}", get(tool_module))
        .route("/fonts/{file}", get(font_file))
        .route("/view3d.js", get(view_script))
        .route("/connect.css", get(connect_style))
        .route("/shapes/construct_shapes.js", get(shapes_script))
        .route("/shapes/construct_shapes_bg.wasm", get(shapes_wasm))
        .merge(kernel_shapes())
        .merge(type_routes())
        .merge(crate::version_routes::routes())
        .route("/workshop/", get(workshop_page))
        .route("/workshop/js/{file}", get(workshop_script))
        .route(
            "/workshop/pkg/construct_workshop.js",
            get(workshop_kernel_script),
        )
        .route(
            "/workshop/pkg/construct_workshop_bg.wasm",
            get(workshop_kernel_wasm),
        )
        .route("/design/vendor/{*file}", get(vendor_file))
        .route("/design/ribbon/ribbon.js", get(ribbon_script))
        .route("/design/ribbon/ribbon.css", get(ribbon_style))
        .route("/health", get(health))
        .route("/auth/login", get(login))
        .route("/auth/callback", get(callback))
        .route("/auth/logout", post(logout))
        .route("/api/me", get(me))
        .route("/api/hubs/{hub}", get(hub))
        .route("/api/projects/{project}", get(project))
        .route(
            "/api/projects/{project}/bridge-targets",
            get(bridge_targets),
        )
        .route("/api/projects/{project}/models/{model}/area", get(area))
        .route(
            "/api/projects/{project}/models/{model}/kind/{kind}",
            get(kind),
        )
        .route("/api/projects/{project}/models/{model}/claims", get(claims))
        .route("/api/projects/{project}/models/{model}/undo", get(undo))
        .route(
            "/api/projects/{project}/models/{model}/parameters/{element}",
            get(parameters),
        )
        .route(
            "/api/projects/{project}/models/{model}/catalog",
            get(catalog),
        )
        .route(
            "/api/projects/{project}/models/{model}/project-parameters",
            get(project_parameters),
        )
        .route("/api/projects/{project}/models/{model}/types", get(types))
        .route("/api/projects/{project}/models/{model}/levels", get(levels))
        .merge(view_routes())
        .merge(schedule_routes())
        .route(
            "/api/projects/{project}/models/{model}/families",
            get(families),
        )
        .route("/api/projects/{project}/models/{model}/rooms", get(rooms))
        .route("/api/projects/{project}/models/{model}/areas", get(areas))
        .route("/api/projects/{project}/models/{model}/stairs", get(stairs))
        .route(
            "/api/projects/{project}/models/{model}/railings",
            get(railings),
        )
        .route(
            "/api/projects/{project}/models/{model}/warnings",
            get(warnings),
        )
        .route(
            "/api/projects/{project}/models/{model}/filled/{element}",
            get(filled),
        )
        .route(
            "/api/projects/{project}/models/{model}/links",
            get(links).post(add_link),
        )
        .route(
            "/api/projects/{project}/models/{model}/record/{hash}",
            get(record),
        )
        .route(
            "/api/projects/{project}/models/{model}/shape/{element}",
            get(shape),
        )
        .route(
            "/api/projects/{project}/models/{model}/export/ifc",
            get(crate::ifc_export::export_ifc),
        )
        .route(
            "/api/projects/{project}/teams/{team}/publish",
            post(publish),
        )
        .route(
            "/api/projects/{project}/teams/{team}/consume",
            post(consume),
        )
        .route(
            "/api/projects/{project}/teams/{team}/packages/{package}/bridge",
            post(bridge),
        )
        .route(
            "/api/projects/{project}/teams/{team}/folders/{folder}/packages/{package}/file",
            get(package_file),
        )
        .route("/ws/{project}", get(ws::upgrade))
        .merge(crate::report::routes())
        .merge(crate::scene_cells::routes())
        .merge(crate::scene_display::routes())
        .merge(crate::scene_displays::routes())
        .merge(crate::scene_occupied::routes())
        .with_state(app)
}

/// A model's views: the list, what one shows, its plan, section or elevation as the server
/// draws it, its graphics rules, its dimensions and its text notes; and its sheets.
fn view_routes() -> Router<Shared> {
    Router::new()
        .route("/api/projects/{project}/models/{model}/views", get(views))
        .route(
            "/api/projects/{project}/models/{model}/views/{view}",
            get(view),
        )
        .route(
            "/api/projects/{project}/models/{model}/views/{view}/plan",
            get(plan),
        )
        .route(
            "/api/projects/{project}/models/{model}/views/{view}/section",
            get(section),
        )
        .route(
            "/api/projects/{project}/models/{model}/views/{view}/graphics",
            get(graphics),
        )
        .route(
            "/api/projects/{project}/models/{model}/fill-patterns",
            get(fill_patterns),
        )
        .route(
            "/api/projects/{project}/models/{model}/views/{view}/text",
            get(text),
        )
        .route(
            "/api/projects/{project}/models/{model}/sheets/{view}/text",
            get(text),
        )
        .route(
            "/api/projects/{project}/models/{model}/views/{view}/dimensions",
            get(dimensions),
        )
        .route(
            "/api/projects/{project}/models/{model}/views/{view}/overrides",
            get(overrides),
        )
        .route(
            "/api/projects/{project}/models/{model}/views/{view}/filters",
            get(filters),
        )
        .route(
            "/api/projects/{project}/models/{model}/view-templates",
            get(view_templates),
        )
        .route(
            "/api/projects/{project}/models/{model}/view-templates/{template}/graphics",
            get(template_graphics),
        )
        .route(
            "/api/projects/{project}/models/{model}/view-templates/{template}/filters",
            get(filters),
        )
        .route(
            "/api/projects/{project}/models/{model}/views/{view}/detail",
            get(detail),
        )
        .route("/api/projects/{project}/models/{model}/sheets", get(sheets))
        .route(
            "/api/projects/{project}/models/{model}/sheets/{sheet}",
            get(sheet),
        )
}

/// A model's schedules: the list, and one with its rows (read only).
fn schedule_routes() -> Router<Shared> {
    Router::new()
        .route(
            "/api/projects/{project}/models/{model}/schedules",
            get(schedules),
        )
        .route(
            "/api/projects/{project}/models/{model}/schedules/{schedule}",
            get(schedule),
        )
        .route(
            "/api/projects/{project}/models/{model}/schedule-categories",
            get(schedule_categories),
        )
}

async fn schedule_categories(
    State(app): State<Shared>,
    Me(person): Me,
    Path((project, model)): Path<(String, String)>,
) -> Result<impl IntoResponse, ApiError> {
    Ok(Json(
        app.service
            .schedule_categories(&person, &id(&project)?, &id(&model)?)
            .await?,
    ))
}

async fn schedules(
    State(app): State<Shared>,
    Me(person): Me,
    Path((project, model)): Path<(String, String)>,
) -> Result<impl IntoResponse, ApiError> {
    Ok(Json(
        app.service
            .schedules(&person, &id(&project)?, &id(&model)?)
            .await?,
    ))
}

async fn schedule(
    State(app): State<Shared>,
    Me(person): Me,
    Path((project, model, schedule)): Path<(String, String, String)>,
) -> Result<impl IntoResponse, ApiError> {
    Ok(Json(
        app.service
            .schedule(&person, &id(&project)?, &id(&model)?, &id(&schedule)?)
            .await?,
    ))
}

/// The Spare Construct demo's own page, unchanged, with the connector added. The page is the
/// layout: its ribbon, docks and views are not copied here, so they stay in step with the demo.
static PAGE: LazyLock<String> = LazyLock::new(|| {
    let demo = include_str!("../../demo/index.html");
    let head = demo.find("</head>").unwrap_or(0);
    let body = demo.rfind("</body>").unwrap_or(demo.len());
    format!(
        "{}{}{}{}{}",
        &demo[..head],
        include_str!("../../app/head.html"),
        &demo[head..body],
        include_str!("../../app/body.html"),
        &demo[body..],
    )
});

async fn page() -> Html<&'static str> {
    Html(PAGE.as_str())
}

const JAVASCRIPT: (header::HeaderName, &str) = (header::CONTENT_TYPE, "text/javascript");
const CSS: (header::HeaderName, &str) = (header::CONTENT_TYPE, "text/css");
/// A record is named by its hash, so it never changes and the browser may keep it for ever.
pub(crate) const FOREVER: (header::HeaderName, &str) = (
    header::CACHE_CONTROL,
    "private, max-age=31536000, immutable",
);

/// The page's entry module: it loads the core and the tools (note A96-tool-architecture.md).
async fn connect_script() -> impl IntoResponse {
    ([JAVASCRIPT], include_str!("../../app/connect.js"))
}

/// The page's core and its tools, each a module the entry imports by its path: embedded as two
/// trees, so adding a tool's file adds no route here (build.rs rebuilds the server when one is added).
static CORE: Dir<'_> = include_dir!("$CARGO_MANIFEST_DIR/../app/core");
static TOOLS: Dir<'_> = include_dir!("$CARGO_MANIFEST_DIR/../app/tools");

/// A module of one of the trees, by its path in it; only `.js` files are served.
fn module(tree: &'static Dir<'static>, file: &str) -> Response {
    match tree.get_file(file) {
        Some(found) if found.path().extension().is_some_and(|e| e == "js") => {
            ([JAVASCRIPT], found.contents()).into_response()
        }
        _ => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn core_module(Path(file): Path<String>) -> Response {
    module(&CORE, &file)
}

async fn tool_module(Path(file): Path<String>) -> Response {
    module(&TOOLS, &file)
}

/// A font file the server measures text in, for the page to draw it in (src/fonts.rs).
async fn font_file(Path(file): Path<String>) -> Response {
    match crate::fonts::file(&file) {
        Some(bytes) => (
            [
                (header::CONTENT_TYPE, "font/ttf"),
                (header::CACHE_CONTROL, "public, max-age=86400"),
            ],
            bytes,
        )
            .into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

/// What the 3D view draws, as a module connect.js loads when the view opens.
async fn view_script() -> impl IntoResponse {
    ([JAVASCRIPT], include_str!("../../app/view3d.js"))
}

async fn connect_style() -> impl IntoResponse {
    ([CSS], include_str!("../../app/connect.css"))
}

/// The geometry the server builds with, compiled for the browser.
async fn shapes_script() -> impl IntoResponse {
    (
        [JAVASCRIPT],
        include_str!("../../app/pkg/construct_shapes.js"),
    )
}

async fn shapes_wasm() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "application/wasm")],
        &include_bytes!("../../app/pkg/construct_shapes_bg.wasm")[..],
    )
}

/// The geometry kernel's builder for the browser, which the page loads for a document on the
/// kernel's edition: only a server built with the `kernel` feature builds such a document, so only
/// it serves the package. It is read from where `scripts/build-shapes-kernel.sh` put it (the
/// `shapes_kernel` setting), since it isn't committed; when it isn't there, the page can't build
/// such a document and shows the stored shapes, as for any edition it can't run.
#[cfg(feature = "kernel")]
fn kernel_shapes() -> Router<Shared> {
    Router::new().route("/shapes/kernel/{file}", get(kernel_shapes_file))
}

#[cfg(not(feature = "kernel"))]
fn kernel_shapes() -> Router<Shared> {
    Router::new()
}

#[cfg(feature = "kernel")]
async fn kernel_shapes_file(State(app): State<Shared>, Path(file): Path<String>) -> Response {
    let kind = match file.as_str() {
        "construct_shapes_kernel.js" => "text/javascript",
        "construct_shapes_kernel_bg.wasm" => "application/wasm",
        _ => return StatusCode::NOT_FOUND.into_response(),
    };
    match tokio::fs::read(app.settings.shapes_kernel.join(&file)).await {
        Ok(bytes) => ([(header::CONTENT_TYPE, kind)], bytes).into_response(),
        Err(_) => StatusCode::NOT_FOUND.into_response(),
    }
}

/// Workshop, the discipline for parts, assemblies and drawings: the demo's own page, which the
/// demo's frame opens at `workshop/`, unchanged, with its scripts and the geometry kernel's builder
/// compiled for the browser (`construct-workshop`).
async fn workshop_page() -> Html<&'static str> {
    Html(include_str!("../../demo/workshop/index.html"))
}

const WORKSHOP_SCRIPTS: [(&str, &str); 6] = [
    ("build.js", include_str!("../../demo/workshop/js/build.js")),
    (
        "drawing.js",
        include_str!("../../demo/workshop/js/drawing.js"),
    ),
    (
        "kernel.js",
        include_str!("../../demo/workshop/js/kernel.js"),
    ),
    ("model.js", include_str!("../../demo/workshop/js/model.js")),
    ("ui.js", include_str!("../../demo/workshop/js/ui.js")),
    (
        "view3d.js",
        include_str!("../../demo/workshop/js/view3d.js"),
    ),
];

async fn workshop_script(Path(file): Path<String>) -> Response {
    WORKSHOP_SCRIPTS
        .iter()
        .find(|(name, _)| *name == file)
        .map_or_else(
            || StatusCode::NOT_FOUND.into_response(),
            |(_, text)| ([JAVASCRIPT], *text).into_response(),
        )
}

async fn workshop_kernel_script() -> impl IntoResponse {
    (
        [JAVASCRIPT],
        include_str!("../../demo/workshop/pkg/construct_workshop.js"),
    )
}

async fn workshop_kernel_wasm() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "application/wasm")],
        &include_bytes!("../../demo/workshop/pkg/construct_workshop_bg.wasm")[..],
    )
}

/// The shared ribbon, at the address the demo's own page asks for.
async fn ribbon_script() -> impl IntoResponse {
    (
        [JAVASCRIPT],
        include_str!("../../../../design/ribbon/ribbon.js"),
    )
}

async fn ribbon_style() -> impl IntoResponse {
    ([CSS], include_str!("../../../../design/ribbon/ribbon.css"))
}

/// The libraries the pages use, copied into the repository so no page loads code from an outside
/// website (`design/vendor/<package>-<version>/`, each with its licence, source and sha256 sums;
/// `tests/hosting.rs` checks the sums and that no page names an outside host for code or styles).
/// A version is part of the folder's name, so a file never changes and the browser may keep it.
static VENDOR: Dir<'_> = include_dir!("$CARGO_MANIFEST_DIR/../../../design/vendor");

/// A file of a vendored package, by its path under `design/vendor`. Only the kinds a page loads are
/// served (not the licence, readme or sums).
async fn vendor_file(Path(file): Path<String>) -> Response {
    let Some(found) = VENDOR.get_file(&file) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let kind = match found.path().extension().and_then(|e| e.to_str()) {
        Some("js") => "text/javascript",
        Some("css") => "text/css",
        Some("png") => "image/png",
        _ => return StatusCode::NOT_FOUND.into_response(),
    };
    ([(header::CONTENT_TYPE, kind), FOREVER], found.contents()).into_response()
}

async fn health(State(app): State<Shared>) -> Result<&'static str, ApiError> {
    app.service.healthy().await?;
    Ok("ok")
}

#[derive(Deserialize)]
struct LoginQuery {
    /// Passed on as OpenID Connect's `login_hint`: which account to offer first.
    hint: Option<String>,
}

fn sign_in_failed(error: SignInError) -> ApiError {
    ApiError(match error {
        SignInError::Expired => Refusal::Bad("That sign-in ran out. Please try again.".to_owned()),
        SignInError::Unknown(who) => Refusal::Refused(format!("{who} isn't on this server yet.")),
        SignInError::Provider(why) => Refusal::Failed(kit_store::StoreError::Unavailable(why)),
        SignInError::Store(e) => Refusal::Failed(e),
    })
}

async fn login(
    State(app): State<Shared>,
    Query(query): Query<LoginQuery>,
) -> Result<Response, ApiError> {
    let url = app
        .service
        .accounts
        .begin(query.hint)
        .await
        .map_err(sign_in_failed)?;
    Ok(Redirect::to(&url).into_response())
}

#[derive(Deserialize)]
struct CallbackQuery {
    code: Option<String>,
    state: Option<String>,
}

async fn callback(
    State(app): State<Shared>,
    jar: CookieJar,
    Query(query): Query<CallbackQuery>,
) -> Result<Response, ApiError> {
    let (Some(code), Some(state)) = (query.code, query.state) else {
        return Err(ApiError(Refusal::Bad("Sign-in was cancelled.".to_owned())));
    };
    let token = app
        .service
        .accounts
        .finish(code, &state)
        .await
        .map_err(sign_in_failed)?;
    let cookie = Cookie::build((COOKIE, token))
        .path("/")
        .http_only(true)
        .same_site(SameSite::Lax)
        .secure(app.settings.public_url.starts_with("https://"))
        .max_age(time::Duration::days(SESSION_DAYS))
        .build();
    Ok((jar.add(cookie), Redirect::to("/")).into_response())
}

async fn logout(State(app): State<Shared>, jar: CookieJar) -> Result<Response, ApiError> {
    if let Some(cookie) = jar.get(COOKIE) {
        app.service.accounts.sign_out(cookie.value()).await?;
    }
    Ok((
        jar.remove(Cookie::build(COOKIE).path("/").build()),
        Redirect::to("/"),
    )
        .into_response())
}

async fn me(State(app): State<Shared>, Me(person): Me) -> Result<Json<Value>, ApiError> {
    Ok(Json(app.service.me(&person).await?))
}

async fn hub(
    State(app): State<Shared>,
    Me(person): Me,
    Path(hub): Path<String>,
) -> Result<Json<Value>, ApiError> {
    Ok(Json(app.service.hub(&person, &id(&hub)?).await?))
}

async fn project(
    State(app): State<Shared>,
    Me(person): Me,
    Path(project): Path<String>,
) -> Result<Json<Value>, ApiError> {
    Ok(Json(app.service.project(&person, &id(&project)?).await?))
}

async fn bridge_targets(
    State(app): State<Shared>,
    Me(person): Me,
    Path(project): Path<String>,
) -> Result<Json<Value>, ApiError> {
    Ok(Json(
        app.service.bridge_targets(&person, &id(&project)?).await?,
    ))
}

#[derive(Deserialize)]
struct ViewQuery {
    level: String,
    x0: i64,
    y0: i64,
    x1: i64,
    y1: i64,
}

async fn area(
    State(app): State<Shared>,
    Me(person): Me,
    Path((project, model)): Path<(String, String)>,
    Query(q): Query<ViewQuery>,
) -> Result<impl IntoResponse, ApiError> {
    let view = View {
        level: id(&q.level)?,
        x0: q.x0,
        y0: q.y0,
        x1: q.x1,
        y1: q.y1,
    };
    Ok(Json(
        app.service
            .area(&person, &id(&project)?, &id(&model)?, &view)
            .await?,
    ))
}

async fn kind(
    State(app): State<Shared>,
    Me(person): Me,
    Path((project, model, kind)): Path<(String, String, String)>,
) -> Result<impl IntoResponse, ApiError> {
    Ok(Json(
        app.service
            .kind(&person, &id(&project)?, &id(&model)?, &id(&kind)?)
            .await?,
    ))
}

async fn parameters(
    State(app): State<Shared>,
    Me(person): Me,
    Path((project, model, element)): Path<(String, String, String)>,
) -> Result<impl IntoResponse, ApiError> {
    Ok(Json(
        app.service
            .parameters(&person, &id(&project)?, &id(&model)?, &id(&element)?)
            .await?,
    ))
}

async fn catalog(
    State(app): State<Shared>,
    Me(person): Me,
    Path((project, model)): Path<(String, String)>,
) -> Result<impl IntoResponse, ApiError> {
    Ok(Json(
        app.service
            .catalog(&person, &id(&project)?, &id(&model)?)
            .await?,
    ))
}

async fn project_parameters(
    State(app): State<Shared>,
    Me(person): Me,
    Path((project, model)): Path<(String, String)>,
) -> Result<impl IntoResponse, ApiError> {
    Ok(Json(
        app.service
            .project_parameters(&person, &id(&project)?, &id(&model)?)
            .await?,
    ))
}

#[derive(Deserialize)]
struct TypesQuery {
    category: Option<u32>,
}

async fn types(
    State(app): State<Shared>,
    Me(person): Me,
    Path((project, model)): Path<(String, String)>,
    Query(q): Query<TypesQuery>,
) -> Result<impl IntoResponse, ApiError> {
    Ok(Json(
        app.service
            .types(&person, &id(&project)?, &id(&model)?, q.category)
            .await?,
    ))
}

async fn levels(
    State(app): State<Shared>,
    Me(person): Me,
    Path((project, model)): Path<(String, String)>,
) -> Result<impl IntoResponse, ApiError> {
    Ok(Json(
        app.service
            .levels(&person, &id(&project)?, &id(&model)?)
            .await?,
    ))
}

async fn wall_types(
    State(app): State<Shared>,
    Me(person): Me,
    Path((project, model)): Path<(String, String)>,
) -> Result<impl IntoResponse, ApiError> {
    Ok(Json(
        app.service
            .wall_types(&person, &id(&project)?, &id(&model)?)
            .await?,
    ))
}

async fn families(
    State(app): State<Shared>,
    Me(person): Me,
    Path((project, model)): Path<(String, String)>,
) -> Result<impl IntoResponse, ApiError> {
    Ok(Json(
        app.service
            .families(&person, &id(&project)?, &id(&model)?)
            .await?,
    ))
}

async fn views(
    State(app): State<Shared>,
    Me(person): Me,
    Path((project, model)): Path<(String, String)>,
) -> Result<impl IntoResponse, ApiError> {
    Ok(Json(
        app.service
            .views(&person, &id(&project)?, &id(&model)?)
            .await?,
    ))
}

async fn fill_patterns(
    State(app): State<Shared>,
    Me(person): Me,
    Path((project, model)): Path<(String, String)>,
) -> Result<impl IntoResponse, ApiError> {
    Ok(Json(
        app.service
            .fill_patterns(&person, &id(&project)?, &id(&model)?)
            .await?,
    ))
}

async fn graphics(
    State(app): State<Shared>,
    Me(person): Me,
    Path((project, model, view)): Path<(String, String, String)>,
) -> Result<impl IntoResponse, ApiError> {
    Ok(Json(
        app.service
            .graphics(&person, &id(&project)?, &id(&model)?, &id(&view)?)
            .await?,
    ))
}

async fn dimensions(
    State(app): State<Shared>,
    Me(person): Me,
    Path((project, model, view)): Path<(String, String, String)>,
) -> Result<impl IntoResponse, ApiError> {
    Ok(Json(
        app.service
            .dimensions(&person, &id(&project)?, &id(&model)?, &id(&view)?)
            .await?,
    ))
}

async fn overrides(
    State(app): State<Shared>,
    Me(person): Me,
    Path((project, model, view)): Path<(String, String, String)>,
) -> Result<impl IntoResponse, ApiError> {
    Ok(Json(
        app.service
            .overrides(&person, &id(&project)?, &id(&model)?, &id(&view)?)
            .await?,
    ))
}

/// The filters of a view or of a view template: the path says which (`views/<id>/filters` or
/// `view-templates/<id>/filters`) and the answer says what it found.
async fn filters(
    State(app): State<Shared>,
    Me(person): Me,
    Path((project, model, owner)): Path<(String, String, String)>,
) -> Result<impl IntoResponse, ApiError> {
    Ok(Json(
        app.service
            .filters(&person, &id(&project)?, &id(&model)?, &id(&owner)?)
            .await?,
    ))
}

async fn view_templates(
    State(app): State<Shared>,
    Me(person): Me,
    Path((project, model)): Path<(String, String)>,
) -> Result<impl IntoResponse, ApiError> {
    Ok(Json(
        app.service
            .view_templates(&person, &id(&project)?, &id(&model)?)
            .await?,
    ))
}

async fn detail(
    State(app): State<Shared>,
    Me(person): Me,
    Path((project, model, view)): Path<(String, String, String)>,
) -> Result<impl IntoResponse, ApiError> {
    Ok(Json(
        app.service
            .detail(&person, &id(&project)?, &id(&model)?, &id(&view)?)
            .await?,
    ))
}

async fn template_graphics(
    State(app): State<Shared>,
    Me(person): Me,
    Path((project, model, template)): Path<(String, String, String)>,
) -> Result<impl IntoResponse, ApiError> {
    Ok(Json(
        app.service
            .template_graphics(&person, &id(&project)?, &id(&model)?, &id(&template)?)
            .await?,
    ))
}

async fn text(
    State(app): State<Shared>,
    Me(person): Me,
    Path((project, model, view)): Path<(String, String, String)>,
) -> Result<impl IntoResponse, ApiError> {
    Ok(Json(
        app.service
            .text(&person, &id(&project)?, &id(&model)?, &id(&view)?)
            .await?,
    ))
}

async fn sheets(
    State(app): State<Shared>,
    Me(person): Me,
    Path((project, model)): Path<(String, String)>,
) -> Result<impl IntoResponse, ApiError> {
    Ok(Json(
        app.service
            .sheets(&person, &id(&project)?, &id(&model)?)
            .await?,
    ))
}

async fn sheet(
    State(app): State<Shared>,
    Me(person): Me,
    Path((project, model, sheet)): Path<(String, String, String)>,
) -> Result<impl IntoResponse, ApiError> {
    Ok(Json(
        app.service
            .sheet(&person, &id(&project)?, &id(&model)?, &id(&sheet)?)
            .await?,
    ))
}

async fn plan(
    State(app): State<Shared>,
    Me(person): Me,
    Path((project, model, view)): Path<(String, String, String)>,
) -> Result<impl IntoResponse, ApiError> {
    Ok(Json(
        app.service
            .plan(&person, &id(&project)?, &id(&model)?, &id(&view)?)
            .await?,
    ))
}

async fn section(
    State(app): State<Shared>,
    Me(person): Me,
    Path((project, model, view)): Path<(String, String, String)>,
) -> Result<impl IntoResponse, ApiError> {
    Ok(Json(
        app.service
            .section(&person, &id(&project)?, &id(&model)?, &id(&view)?)
            .await?,
    ))
}

async fn floor_types(
    State(app): State<Shared>,
    Me(person): Me,
    Path((project, model)): Path<(String, String)>,
) -> Result<impl IntoResponse, ApiError> {
    Ok(Json(
        app.service
            .floor_types(&person, &id(&project)?, &id(&model)?)
            .await?,
    ))
}

async fn columns(
    State(app): State<Shared>,
    Me(person): Me,
    Path((project, model)): Path<(String, String)>,
) -> Result<impl IntoResponse, ApiError> {
    Ok(Json(
        app.service
            .columns(&person, &id(&project)?, &id(&model)?)
            .await?,
    ))
}

async fn ceiling_types(
    State(app): State<Shared>,
    Me(person): Me,
    Path((project, model)): Path<(String, String)>,
) -> Result<impl IntoResponse, ApiError> {
    Ok(Json(
        app.service
            .ceiling_types(&person, &id(&project)?, &id(&model)?)
            .await?,
    ))
}

async fn roof_types(
    State(app): State<Shared>,
    Me(person): Me,
    Path((project, model)): Path<(String, String)>,
) -> Result<impl IntoResponse, ApiError> {
    Ok(Json(
        app.service
            .roof_types(&person, &id(&project)?, &id(&model)?)
            .await?,
    ))
}

async fn stairs(
    State(app): State<Shared>,
    Me(person): Me,
    Path((project, model)): Path<(String, String)>,
) -> Result<impl IntoResponse, ApiError> {
    Ok(Json(
        app.service
            .stairs(&person, &id(&project)?, &id(&model)?)
            .await?,
    ))
}

async fn railings(
    State(app): State<Shared>,
    Me(person): Me,
    Path((project, model)): Path<(String, String)>,
) -> Result<impl IntoResponse, ApiError> {
    Ok(Json(
        app.service
            .railings(&person, &id(&project)?, &id(&model)?)
            .await?,
    ))
}

async fn curtain_types(
    State(app): State<Shared>,
    Me(person): Me,
    Path((project, model)): Path<(String, String)>,
) -> Result<impl IntoResponse, ApiError> {
    Ok(Json(
        app.service
            .curtain_types(&person, &id(&project)?, &id(&model)?)
            .await?,
    ))
}

async fn rooms(
    State(app): State<Shared>,
    Me(person): Me,
    Path((project, model)): Path<(String, String)>,
) -> Result<impl IntoResponse, ApiError> {
    Ok(Json(
        app.service
            .rooms(&person, &id(&project)?, &id(&model)?)
            .await?,
    ))
}

async fn areas(
    State(app): State<Shared>,
    Me(person): Me,
    Path((project, model)): Path<(String, String)>,
) -> Result<impl IntoResponse, ApiError> {
    Ok(Json(
        app.service
            .areas(&person, &id(&project)?, &id(&model)?)
            .await?,
    ))
}

async fn warnings(
    State(app): State<Shared>,
    Me(person): Me,
    Path((project, model)): Path<(String, String)>,
) -> Result<impl IntoResponse, ApiError> {
    Ok(Json(
        app.service
            .warnings(&person, &id(&project)?, &id(&model)?)
            .await?,
    ))
}

/// A page asks for the filling of every wall it holds when a wall changes, and an entry that deletes one
/// may be ordered before its ask is read (a browser queues its asks, and sends some after the entry
/// that deletes the element has been ordered). That is not a fault of the page or of the server, so
/// the answer is not an error: `{ "gone": true }`, which the page takes as nothing to build. Anything
/// else that is refused stays a refusal.
fn filling(answer: Result<FilledView, Refusal>) -> Result<Value, Refusal> {
    match answer {
        Ok(view) => serde_json::to_value(view)
            .map_err(|e| Refusal::Failed(kit_store::StoreError::Damaged(e.to_string()))),
        Err(Refusal::NotFound) => Ok(json!({ "gone": true })),
        Err(other) => Err(other),
    }
}

async fn filled(
    State(app): State<Shared>,
    Me(person): Me,
    Path((project, model, element)): Path<(String, String, String)>,
) -> Result<impl IntoResponse, ApiError> {
    let answer = app
        .service
        .filled(&person, &id(&project)?, &id(&model)?, &id(&element)?)
        .await;
    Ok(Json(filling(answer)?))
}

async fn view(
    State(app): State<Shared>,
    Me(person): Me,
    Path((project, model, view)): Path<(String, String, String)>,
) -> Result<impl IntoResponse, ApiError> {
    Ok(Json(
        app.service
            .view(&person, &id(&project)?, &id(&model)?, &id(&view)?)
            .await?,
    ))
}

async fn undo(
    State(app): State<Shared>,
    Me(person): Me,
    Path((project, model)): Path<(String, String)>,
) -> Result<impl IntoResponse, ApiError> {
    Ok(Json(
        app.service
            .undo(&person, &id(&project)?, &id(&model)?)
            .await?,
    ))
}

async fn claims(
    State(app): State<Shared>,
    Me(person): Me,
    Path((project, model)): Path<(String, String)>,
) -> Result<Json<Value>, ApiError> {
    Ok(Json(
        app.service
            .claims(&person, &id(&project)?, &id(&model)?)
            .await?,
    ))
}

async fn record(
    State(app): State<Shared>,
    Me(person): Me,
    Path((project, model, hash)): Path<(String, String, String)>,
) -> Result<impl IntoResponse, ApiError> {
    let row = app
        .service
        .record(&person, &id(&project)?, &id(&model)?, &id(&hash)?)
        .await?;
    Ok(([FOREVER], Json(row)))
}

#[derive(Deserialize)]
struct ShapeQuery {
    lod: Option<u32>,
}

async fn shape(
    State(app): State<Shared>,
    Me(person): Me,
    Path((project, model, element)): Path<(String, String, String)>,
    Query(q): Query<ShapeQuery>,
) -> Result<impl IntoResponse, ApiError> {
    let row = app
        .service
        .shape(&person, &id(&project)?, &id(&model)?, &id(&element)?, q.lod)
        .await?;
    Ok(Json(row))
}

#[derive(Deserialize)]
struct PublishBody {
    model: String,
}

async fn publish(
    State(app): State<Shared>,
    Me(person): Me,
    Path((project, team)): Path<(String, String)>,
    Json(body): Json<PublishBody>,
) -> Result<impl IntoResponse, ApiError> {
    let item = app
        .service
        .publish(&person, &id(&project)?, &id(&team)?, &id(&body.model)?)
        .await?;
    Ok(Json(item))
}

#[derive(Deserialize)]
struct BridgeBody {
    to_project: String,
    to_team: String,
}

async fn bridge(
    State(app): State<Shared>,
    Me(person): Me,
    Path((project, team, package)): Path<(String, String, String)>,
    Json(body): Json<BridgeBody>,
) -> Result<Json<Value>, ApiError> {
    let (project, team, package) = (id(&project)?, id(&team)?, id(&package)?);
    let (to_project, to_team) = (id(&body.to_project)?, id(&body.to_team)?);
    app.service
        .bridge(&person, &project, &team, &package, &to_project, &to_team)
        .await?;
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
struct ConsumeBody {
    incoming: String,
}

async fn consume(
    State(app): State<Shared>,
    Me(person): Me,
    Path((project, team)): Path<(String, String)>,
    Json(body): Json<ConsumeBody>,
) -> Result<impl IntoResponse, ApiError> {
    let item = app
        .service
        .consume(&person, &id(&project)?, &id(&team)?, &id(&body.incoming)?)
        .await?;
    Ok(Json(item))
}

async fn package_file(
    State(app): State<Shared>,
    Me(person): Me,
    Path((project, team, folder, package)): Path<(String, String, String, String)>,
) -> Result<impl IntoResponse, ApiError> {
    let (project, team, folder, package) = (id(&project)?, id(&team)?, id(&folder)?, id(&package)?);
    let bytes = app
        .service
        .package_file(&person, &project, &team, &folder, &package)
        .await?;
    Ok(([(header::CONTENT_TYPE, "application/json"), FOREVER], bytes))
}

async fn links(
    State(app): State<Shared>,
    Me(person): Me,
    Path((project, model)): Path<(String, String)>,
) -> Result<impl IntoResponse, ApiError> {
    Ok(Json(
        app.service
            .links(&person, &id(&project)?, &id(&model)?)
            .await?,
    ))
}

#[derive(Deserialize)]
struct LinkBody {
    kind: LinkKind,
    team: Option<String>,
    source: String,
}

async fn add_link(
    State(app): State<Shared>,
    Me(person): Me,
    Path((project, model)): Path<(String, String)>,
    Json(body): Json<LinkBody>,
) -> Result<Json<Value>, ApiError> {
    let team = body.team.as_deref().map(id).transpose()?;
    let source = id(&body.source)?;
    app.service
        .add_link(
            &person,
            &id(&project)?,
            &id(&model)?,
            body.kind,
            team.as_ref(),
            &source,
        )
        .await?;
    Ok(Json(json!({ "ok": true })))
}

#[cfg(test)]
mod tests {
    use super::filling;
    use crate::service::{FilledView, Refusal};
    use serde_json::json;

    fn view() -> FilledView {
        FilledView {
            head: 7,
            recipe: None,
            failed: None,
            cut_by: None,
            room: None,
            area: None,
            curtain: None,
            placement: None,
            cut: None,
        }
    }

    /// An element that is not there is an answer a page can take, not an error.
    #[test]
    fn an_element_that_is_not_there_answers_gone_and_not_an_error() {
        assert_eq!(
            filling(Err(Refusal::NotFound)).unwrap(),
            json!({ "gone": true })
        );
    }

    /// A filling is told as it was, and every other refusal is still a refusal.
    #[test]
    fn a_filling_is_told_as_it_is_and_other_refusals_stay_refusals() {
        assert_eq!(filling(Ok(view())).unwrap(), json!({ "head": 7 }));
        assert!(matches!(
            filling(Err(Refusal::Refused("No.".to_owned()))),
            Err(Refusal::Refused(_))
        ));
        assert!(matches!(
            filling(Err(Refusal::SignIn)),
            Err(Refusal::SignIn)
        ));
        assert!(matches!(
            filling(Err(Refusal::Bad("Bad.".to_owned()))),
            Err(Refusal::Bad(_))
        ));
    }
}
