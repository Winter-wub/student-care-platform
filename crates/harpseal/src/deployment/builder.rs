//! `Deployment::builder()`: collects the parts, runs every
//! `Module::register`, and refuses every misconfiguration with a
//! [`BuildError`] before anything runs.

use std::collections::HashMap;
use std::sync::Arc;

mod checks;
mod menu_checks;

use super::routes::Routes;
use super::{Deployment, Registry, Route};
use crate::config::DeploymentConfig;
use crate::error::{BuildError, Part};
use crate::kernel::Kernel;
use crate::manifest::{Catalog, MenuEntrySpec, Permission};
use crate::{Channel, Module, ModuleRegistrar, Services, VerificationMethod};

/// Assembles a [`Deployment`]: config, the runtime's [`Services`], Channels,
/// a Verification Method and Modules. Nothing is checked until
/// [`DeploymentBuilder::build`].
#[derive(Default)]
pub struct DeploymentBuilder {
    config: Option<DeploymentConfig>,
    services: Option<Services>,
    channels: Vec<Arc<dyn Channel>>,
    modules: Vec<Box<dyn Module>>,
    verification: Option<Arc<dyn VerificationMethod>>,
    dev: bool,
}

impl DeploymentBuilder {
    /// The parsed `deployment.toml`.
    pub fn config(mut self, c: DeploymentConfig) -> Self {
        self.config = Some(c);
        self
    }
    /// The runtime: `harpseal_runtime_native::services(..)` or
    /// `harpseal_runtime_cloudflare::services(..)`.
    pub fn runtime(mut self, s: Services) -> Self {
        self.services = Some(s);
        self
    }
    /// Adds a Channel. Kinds must be unique.
    pub fn channel(mut self, c: impl Channel + 'static) -> Self {
        self.channels.push(Arc::new(c));
        self
    }
    /// The Verification Method (e.g. `EmailOtp`).
    pub fn verification(mut self, v: impl VerificationMethod + 'static) -> Self {
        self.verification = Some(Arc::new(v));
        self
    }
    /// Dev mode (#131, #133): the Channels that are [`Channel::dev_only`]
    /// (the Fake Channel) take traffic (webhooks, Mini App sign-in, the
    /// link flow, sends), and the back office offers them (their empty
    /// Link rows, Manual Link and usage). Off by default: they are then
    /// refused, whatever their secret. Turn it on only for a local demo or
    /// tests, never in production. A
    /// [`crate::VerificationMethod::dev_only`] method (a fixed dev OTP) is
    /// refused unless it is on.
    pub fn dev(mut self, on: bool) -> Self {
        self.dev = on;
        self
    }
    /// Adds a Module. The Kernel is always registered first, implicitly.
    pub fn module(mut self, m: impl Module) -> Self {
        self.modules.push(Box::new(m));
        self
    }

    /// Runs every `Module::register`, merges, validates.
    pub fn build(self) -> Result<Deployment, BuildError> {
        let mut config = self.config.ok_or(BuildError::Missing(Part::Config))?;
        // Public fields can bypass `from_toml`; the values reach the page head.
        config
            .branding
            .check()
            .map_err(|e| BuildError::InvalidConfig(e.to_string()))?;
        config
            .roster
            .check(&config.default_locale, &config.known_locales())
            .map_err(|e| BuildError::InvalidConfig(e.to_string()))?;
        config
            .backup
            .check()
            .map_err(|e| BuildError::InvalidConfig(e.to_string()))?;
        config
            .announcements
            .check()
            .map_err(|e| BuildError::InvalidConfig(e.to_string()))?;
        let services = self.services.ok_or(BuildError::Missing(Part::Runtime))?;
        let verification = self
            .verification
            .ok_or(BuildError::Missing(Part::Verification))?;
        // A fixed dev OTP (or any dev-only method) never outside dev mode.
        if verification.dev_only() && !self.dev {
            return Err(BuildError::DevOnlyVerification(verification.id()));
        }
        if self.channels.is_empty() {
            return Err(BuildError::Missing(Part::Channel));
        }
        for (i, c) in self.channels.iter().enumerate() {
            if self.channels[..i].iter().any(|d| d.kind() == c.kind()) {
                return Err(BuildError::DuplicateChannel(c.kind()));
            }
        }
        let kernel: Box<dyn Module> = Box::new(Kernel);
        let mut collected = Collected::default();
        let mut names: Vec<&'static str> = Vec::new();
        checks::module_names(&self.modules)?;
        for m in std::iter::once(&kernel).chain(self.modules.iter()) {
            if names.contains(&m.name()) {
                return Err(BuildError::DuplicateModule(m.name().into()));
            }
            names.push(m.name());
            let mut r = ModuleRegistrar::new(m.name());
            m.register(&mut r);
            if m.name() == crate::kernel::NAME {
                r.messages(crate::auth::TEXTS);
            }
            collected.absorb(r)?;
        }
        collected.check(&config, &self.channels)?;
        // The nightly backup (#78) runs on the TOML's `[backup] schedule`.
        if let Some(s) = crate::kernel::admin::backup_schedule(&config)? {
            collected.schedules.push(s);
        }
        let mut catalog = collected.catalog;
        checks::toml_texts(&config, &catalog)?;
        config.apply_texts(&mut catalog);
        check_menu_texts(&collected.menu, &catalog)?;
        menu_checks::keys(&catalog, &config.menu)?;
        checks::nav(&collected.nav, &catalog)?;
        checks::upload_columns(&collected.uploads, &catalog)?;
        crate::module::check_settings(&collected.settings, &collected.permissions, &catalog)?;
        let mut nav = collected.nav;
        nav.extend(crate::kernel::admin::settings_nav(&collected.settings));
        let nav = checks::nav_items(nav);
        let status = checks::status_cards(collected.status, &collected.permissions, &catalog)?;
        let top_bar = checks::top_bar(collected.top_bar, &collected.permissions)?;
        let public: Vec<_> = collected.public.iter().map(|(m, p, _)| (*m, *p)).collect();
        let app_links = crate::kernel::app::check_links(collected.app_links, &public, &catalog)?;
        let mut menu: Vec<MenuEntrySpec> = collected.menu.into_iter().map(|(_, e)| e).collect();
        menu.sort_by_key(|e| e.order);
        menu_checks::variants(&config.menu, &menu, &app_links)?;
        let queue =
            crate::jobs::Jobs::new(collected.jobs.keys().copied().collect(), services.clone());
        Ok(Deployment {
            config: Arc::new(config),
            queue,
            services,
            channels: self.channels,
            dev: self.dev,
            verification,
            catalog: Arc::new(catalog),
            inbound_queues: Default::default(),
            branding: Default::default(),
            registry: Arc::new(Registry {
                permissions: collected.permissions,
                menu,
                actions: collected.actions,
                action_prefixes: collected.action_prefixes,
                jobs: collected.jobs,
                schedules: collected.schedules,
                migrations: collected.migrations,
                back_office: collected.back_office,
                uploads: collected.uploads,
                public: collected.public,
                nav,
                status,
                top_bar,
                left_out: collected.left_out,
                app_links,
                settings: collected.settings.into(),
                assistant: collected.assistant,
            }),
        })
    }
}

type BackOffice = Vec<(&'static str, &'static str, &'static str, Route)>;
type Actions = HashMap<crate::ActionId, (&'static str, Arc<dyn crate::ActionHandler>)>;
type Prefixes = Vec<(&'static str, &'static str, Arc<dyn crate::ActionHandler>)>;

/// Everything every Module registered, merged.
struct Collected {
    permissions: Vec<Permission>,
    menu: Vec<(&'static str, MenuEntrySpec)>,
    actions: Actions,
    action_prefixes: Prefixes,
    jobs: HashMap<&'static str, (crate::JobSpec, Arc<dyn crate::JobHandler>)>,
    schedules: Vec<(&'static str, crate::jobs::cron::Schedule)>,
    migrations: Vec<crate::Migration>,
    back_office: BackOffice,
    uploads: Vec<crate::module::UploadSpec>,
    public: Vec<(&'static str, &'static str, Route)>,
    routes: Routes,
    mini_app_users: Vec<&'static str>,
    catalog: Catalog,
    nav: Vec<(&'static str, crate::module::NavSpec)>,
    app_links: Vec<(&'static str, crate::module::AppLinkSpec)>,
    settings: Vec<crate::module::SettingSpec>,
    status: Vec<(&'static str, crate::module::StatusSpec)>,
    top_bar: Vec<(&'static str, crate::module::TopBarSpec)>,
    left_out: Vec<&'static str>,
    assistant: crate::modules::assistant::Registered,
}

impl Default for Collected {
    fn default() -> Self {
        Self {
            permissions: Vec::new(),
            menu: Vec::new(),
            actions: HashMap::new(),
            action_prefixes: Vec::new(),
            jobs: HashMap::new(),
            schedules: Vec::new(),
            migrations: Vec::new(),
            back_office: Vec::new(),
            uploads: Vec::new(),
            public: Vec::new(),
            routes: Routes::new(),
            mini_app_users: Vec::new(),
            catalog: Catalog::default(),
            nav: Vec::new(),
            app_links: Vec::new(),
            settings: Vec::new(),
            status: Vec::new(),
            top_bar: Vec::new(),
            left_out: Vec::new(),
            assistant: Default::default(),
        }
    }
}

impl Collected {
    fn absorb(&mut self, r: ModuleRegistrar) -> Result<(), BuildError> {
        let module = r.module;
        checks::kernel_namespace(&r)?;
        for (id, h) in r.actions {
            if self.actions.contains_key(&id) {
                return Err(BuildError::DuplicateAction(id));
            }
            self.actions.insert(id, (module, h));
        }
        for (prefix, h) in r.action_prefixes {
            self.action_prefixes.push((prefix, module, h));
        }
        for (path, route) in r.public {
            self.routes.public(module, path)?;
            self.public.push((module, path, route));
        }
        if let Some(path) = crate::module::orphan_columns(&r.uploads) {
            let path = path.into();
            return Err(BuildError::InvalidRoute { module, path });
        }
        for (permission, path, route) in r.back_office {
            self.routes.back_office(module, path)?;
            self.back_office.push((module, permission, path, route));
        }
        // The template of an upload with columns (#127).
        for u in r.uploads.iter().filter(|u| u.columns.is_some()) {
            self.routes
                .back_office(module, &format!("{}/template.csv", u.path))?;
        }
        self.uploads.extend(r.uploads);
        for (spec, h) in r.jobs {
            if let Some(cron) = spec.schedule {
                let s = crate::jobs::cron::parse(cron).map_err(|reason| {
                    BuildError::InvalidSchedule {
                        kind: spec.kind.into(),
                        schedule: cron.into(),
                        reason,
                    }
                })?;
                self.schedules.push((spec.kind, s));
            }
            if self.jobs.insert(spec.kind, (spec, h)).is_some() {
                return Err(BuildError::DuplicateJob(spec.kind.into()));
            }
        }
        for p in r.permissions {
            if self.permissions.iter().any(|q| q.id == p.id) {
                return Err(BuildError::DuplicatePermission(p.id.into()));
            }
            self.permissions.push(p);
        }
        for e in r.catalog {
            self.catalog.insert(e.locale, e.key, e.text);
        }
        self.menu.extend(r.menu.into_iter().map(|e| (module, e)));
        self.nav.extend(r.nav.into_iter().map(|n| (module, n)));
        self.status
            .extend(r.status.into_iter().map(|c| (module, c)));
        self.top_bar
            .extend(r.top_bar.into_iter().map(|l| (module, l)));
        if r.left_out.contains(&"") {
            return Err(BuildError::EmptyTablePrefix { module });
        }
        self.left_out.extend(r.left_out);
        self.app_links
            .extend(r.app_links.into_iter().map(|l| (module, l)));
        crate::module::absorb_settings(&mut self.settings, r.settings)?;
        self.assistant.absorb(module, r.assistant)?;
        self.migrations.extend(r.migrations);
        if !r.mini_app_paths.is_empty() {
            self.mini_app_users.push(module);
        }
        Ok(())
    }

    /// Checks that need every Module's Permissions first.
    fn check(
        &self,
        config: &DeploymentConfig,
        channels: &[Arc<dyn Channel>],
    ) -> Result<(), BuildError> {
        let known = |id: &str| self.permissions.iter().any(|p| p.id == id);
        for (module, permission, _, _) in &self.back_office {
            if !known(permission) {
                return Err(BuildError::UnguardedRoute { module, permission });
            }
        }
        for (role, perms) in &config.roles {
            if let Some(p) = perms.iter().find(|p| !known(p)) {
                return Err(BuildError::UnknownPermission {
                    role: role.clone(),
                    permission: p.clone(),
                });
            }
        }
        self.check_prefixes()?;
        self.assistant.check(known)?;
        for module in &self.mini_app_users {
            if let Some(c) = channels.iter().find(|c| c.mini_app().is_none()) {
                return Err(BuildError::MiniAppUnavailable {
                    module,
                    channel: c.kind(),
                });
            }
        }
        Ok(())
    }
}

impl Collected {
    /// Action prefixes end with `.`, never overlap, and cover no exact id.
    fn check_prefixes(&self) -> Result<(), BuildError> {
        let refuse = |p: &str| {
            let id =
                crate::ActionId::new(p).map_err(|e| BuildError::InvalidConfig(e.to_string()))?;
            Err(BuildError::DuplicateAction(id))
        };
        for (i, (p, _, _)) in self.action_prefixes.iter().enumerate() {
            if !p.ends_with('.') {
                return refuse(p);
            }
            let overlaps = self.action_prefixes[..i]
                .iter()
                .any(|(q, _, _)| p.starts_with(q) || q.starts_with(p));
            if overlaps || self.actions.keys().any(|id| id.as_str().starts_with(p)) {
                return refuse(p);
            }
        }
        Ok(())
    }
}

/// Every Menu label must have a text in the default Locale (the fallback).
fn check_menu_texts(
    menu: &[(&'static str, MenuEntrySpec)],
    catalog: &Catalog,
) -> Result<(), BuildError> {
    let locale = catalog.default_locale();
    match menu
        .iter()
        .find(|(_, e)| !catalog.has(&locale, e.label_key))
    {
        Some((module, e)) => Err(BuildError::UnknownText {
            source: format!("module `{module}`"),
            key: e.label_key.into(),
        }),
        None => Ok(()),
    }
}
