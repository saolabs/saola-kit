#![cfg(all(feature = "permission", feature = "module"))]

//! Khai báo quyền một lần ở router: vừa chặn truy cập (401/403/200) vừa vào ma trận quyền.

use laravel::Application;
use laravel::auth::{Authenticatable, RememberToken};
use laravel::config::database::ConnectionConfig;
use laravel::hash::PasswordHash;
use laravel::model::{create, model};
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use saola_kit::SaolaServiceProvider;
use saola_kit::context::router::SharedRouteIndex;
use saola_kit::context::{ContextRoutes, ContextSpec, ContextTarget};
use saola_kit::module::SaolaModule;
use saola_permission::{
    Operation, PermissionManager, PermissionRequirement, PermissionServiceProvider, PermissionSubject,
    PermissionTables, RoleRef, SubjectId, SubjectKeyType, create_permission_tables,
};

#[model(table = "users")]
#[derive(Authenticatable)]
pub struct TestUser {
    pub id: i64,
    pub name: String,
    pub email: String,
    #[serde(skip)]
    pub password: PasswordHash,
    #[serde(skip)]
    pub remember_token: Option<RememberToken>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl PermissionSubject for TestUser {
    fn permission_subject_id(&self) -> SubjectId {
        SubjectId::Int(self.id)
    }

    fn permission_subject_type(&self) -> &'static str {
        "App\\Models\\User"
    }
}

struct Categories;

impl SaolaModule for Categories {
    fn name(&self) -> &'static str {
        "categories"
    }

    fn routes(&self, ctx: &mut ContextRoutes<'_>) {
        if !ctx.is("admin") {
            return;
        }
        ctx.enforce_with::<TestUser>();
        // Context admin cần Access; module categories cần thêm thao tác theo từng route.
        ctx.require(&[Operation::Access], |ctx| {
            ctx.module("categories", "/categories", |m| {
                m.get("/", async || "list").permission(&[Operation::Read]).name("index");
                m.delete("/{id}", async || "deleted").permission(&[Operation::Delete]).name("delete");
                m.get("/open", async || "open-to-admins").name("open");
            });
        });
        // Ngoài nhóm quyền: không bị chặn, không vào ma trận.
        ctx.module("public", "/public", |m| {
            m.get("/", async || "public").name("index");
        });
    }
}

#[tokio::test]
async fn route_permissions_enforce_and_fill_matrix() -> laravel::Result<()> {
    let provider = SaolaServiceProvider::new()
        .with_context(
            ContextSpec::new("admin")
                .with_prefix("/admin")
                .with_target(ContextTarget::WebHydrate)
                .with_priority(5),
        )
        .with_module(Categories);

    let app = Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_config(|config, _| {
            let mut connection = ConnectionConfig::new("sqlite::memory:");
            connection.max_connections = 1;
            config.database.default = "app".into();
            config.database.add_connection("app", connection);
        })
        .with_providers(move |providers| {
            providers.add(PermissionServiceProvider::new());
            providers.add(provider);
        })
        .with_auth(|auth, _| {
            auth.session::<laravel::model::Users<TestUser>>();
        })
        .create();

    app.scope(async || {
        laravel::db::transaction(async |tx| {
            tx.schema()
                .create("users", |table| {
                    table.id();
                    table.string("name");
                    table.string("email").unique();
                    table.string("password");
                    table.remember_token();
                    table.timestamps();
                })
                .await?;
            create_permission_tables(tx, &PermissionTables::default(), SubjectKeyType::Int).await?;
            Ok(())
        })
        .await
    })
    .await?;

    let mgr = app
        .scope(async || laravel::resolve::<PermissionManager>().await.map(|m| (*m).clone()))
        .await?;
    let (reader, nobody) = app
        .scope(async || {
            mgr.sync_catalog(&[
                PermissionRequirement::new("admin", Vec::<String>::new(), Operation::Access)?,
                PermissionRequirement::new("admin", ["categories"], Operation::Read)?,
                PermissionRequirement::new("admin", ["categories"], Operation::Delete)?,
            ])
            .await?;
            let role = mgr.create_role("reader", None).await?;
            mgr.grant_permissions(role.id, "admin", &[], &[Operation::Access]).await?;
            mgr.grant_permissions(role.id, "admin", &["categories"], &[Operation::Read]).await?;
            let reader = create!(TestUser { name: "R", email: "r@x.test", password: "secret" }).await?;
            mgr.assign_roles(&reader, &[RoleRef::from(&role)]).await?;
            let nobody = create!(TestUser { name: "N", email: "n@x.test", password: "secret" }).await?;
            Ok::<_, laravel::Error>((reader, nobody))
        })
        .await?;

    app.get("/admin/categories").await.assert_unauthorized();
    app.get("/admin/categories").acting_as(&nobody).await.assert_forbidden();
    app.get("/admin/categories").acting_as(&reader).await.assert_ok().assert_see("list");
    // có Read nhưng thiếu Delete
    app.delete("/admin/categories/1").acting_as(&reader).await.assert_forbidden();
    // route không khai thao tác riêng vẫn mang quyền Access kế thừa
    app.get("/admin/categories/open").acting_as(&reader).await.assert_ok();
    app.get("/admin/categories/open").acting_as(&nobody).await.assert_forbidden();
    app.get("/admin/public").await.assert_ok();

    let matrix = app
        .scope(async || laravel::resolve::<SharedRouteIndex>().await.map(|i| i.permissions().matrix(None)))
        .await?;
    let mut rows: Vec<_> = matrix
        .iter()
        .map(|r| {
            let mut ops: Vec<_> = r.required_permissions.iter().map(|q| q.key()).collect();
            ops.sort();
            (r.route_name.clone().unwrap_or_default(), ops)
        })
        .collect();
    rows.sort();
    let names: Vec<_> = rows.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(names, ["admin.categories.delete", "admin.categories.index", "admin.categories.open"]);
    assert_eq!(rows[1].1.len(), 2, "index cần Access + Read: {rows:?}");
    assert_eq!(rows[2].1.len(), 1, "open chỉ cần Access: {rows:?}");
    Ok(())
}
