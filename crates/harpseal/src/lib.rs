//! `harpseal`: the platform-neutral Core of a student care Deployment.
//!
//! A Deployment is assembled with [`Deployment::builder`] from a parsed
//! `deployment.toml` ([`DeploymentConfig`]), the runtime's [`Services`] (six
//! ports: [`Db`], [`FileStore`], [`EmailSender`], [`HttpClient`], [`Clock`],
//! [`Random`]), one or more [`Channel`]s, a [`VerificationMethod`] and any
//! number of [`Module`]s. `build()` returns a [`BuildError`] for every
//! misconfiguration; [`Deployment::migrate`] applies the Kernel's and the
//! Modules' migrations; [`Deployment::router`] is the axum `Router` both
//! runtimes serve.
//!
//! Every type a Deployment or Module author needs is re-exported here. The
//! modules [`render`] (helpers for Channel adapters), [`ui`] (the shared page
//! layout), [`password`] (Staff password hashing) and [`audit`] (the audit
//! writer every Staff write goes through) group free functions;
//! [`sheet`] reads CSV and XLSX uploads (the roster import's reader);
//! [`backup`] dumps and restores a whole Deployment through its ports. Back-office
//! handlers extract [`CurrentStaff`] and [`RequestCtx`]; [`web`] re-exports
//! the `axum` and `maud` a Module's pages are written with, so a Deployment
//! needs no `axum` of its own (`maud` stays, for its `html!` macro).
//! The Kernel's schema is not public API.
//!
//! Everything here compiles to `wasm32-unknown-unknown`; nothing names a
//! runtime type.

#![warn(missing_docs)]
#![forbid(unsafe_code)]

mod auth;
mod channel;
mod client_ip;
mod config;
mod delivery;
mod deployment;
mod error;
mod file_key;
mod id;
mod inbound;
mod jobs;
mod kernel;
mod manifest;
mod message;
mod migrate;
mod module;
mod port_types;
mod ports;
mod reply_to;
mod report;
mod resend;
mod sql_like;
mod sql_split;
mod verification;

pub mod audit;
pub mod backup;
pub mod modules;
pub mod password;
pub mod render;
pub mod rich_text;
pub mod sheet;
pub mod ui;
pub mod web;

#[cfg(feature = "fixtures")]
pub mod fixtures;

pub use audit::{Actor, PeerIp, RequestCtx, Target};
pub use auth::{
    ADMINISTRATOR_ROLE, CurrentStaff, MAX_DISPLAY_NAME_CHARS, MIN_PASSWORD_CHARS, NewStaff,
    check_display_name, check_password_rules, create_staff, ensure_role, first_administrator,
    rename_staff, role_permissions, set_roles, set_temporary_password, staff_count,
};
pub use channel::{
    Channel, DeleteMessage, EditMessage, MenuArea, MenuArt, MenuImageProblem, MenuImages,
    MenuLayout, MenuRelinked, MenuRetire, MenuSlot, MiniApp, Multicast, ResumeToken,
    SendAttachment, WebClient,
};
pub use config::{
    AnnouncementsConfig, AttrError, AttributeSpec, AttributeType, BackupConfig, BrandingConfig,
    ConsentConfig, DeploymentConfig, InboundConfig, LocaleColumn, MenuConfig, MenuVariant,
    MiniAppConfig, OtpConfig, PublicUrl, QuotaConfig, RetentionConfig, RosterConfig, StaffConfig,
    StudentConfig, TagsColumn,
};
pub use delivery::{
    BatchReceipt, Capabilities, Capability, ChannelAccountId, ChannelKind, Delivery, Inbound,
    IncomingFile, Metering, PlatformMessageId, ReplyToken, SendReceipt, StudentId, Timestamp,
    WebhookRequest,
};
pub use deployment::{
    Background, BackgroundTask, Deployment, DeploymentBuilder, ManySent, SendOptions, Slot,
    SlotFuture, Spawner, TickReport, WebhookReport,
};
pub use error::{BuildError, Error, Part, Result};
pub use file_key::check_file_key;
pub use jobs::{JobId, Jobs};
pub use kernel::admin::texts_api as texts;
pub use kernel::app::{AppForm, AppStudent};
pub use kernel::audience;
pub use kernel::branding::api as branding;
pub use kernel::links;
pub use kernel::links::LinkChange;
pub use kernel::roster::api as roster;
pub use kernel::students;
pub use kernel::usage::api as usage;
pub use manifest::{Catalog, CatalogEntry, Job, JobSpec, MenuEntrySpec, Migration, Permission};
pub use message::{
    ActionId, Attachment, Button, Card, CardImage, CardList, Choices, Locale, Menu, MenuEntry,
    MenuKey, Message,
};
pub use migrate::{MigrationReport, migrate};
pub use module::NumberRange;
pub use module::UploadColumn;
pub use module::{
    ActionContext, ActionHandler, AppState, CONFIRMED_KEEP_MS, JobContext, JobHandler, KeptUpload,
    MAX_LINE_CHARS, MAX_MULTILINE_CHARS, MAX_UPLOAD_BYTES, Module, ModuleRegistrar, PageState,
    SettingKind, SettingValue, Settings, SheetKind, SheetUpload, UPLOAD_KEEP_MS, UploadRejection,
    Uploads,
};
pub use module::{CardState, NavGroup, StatusCard, StatusSource};
pub use module::{
    DEFAULT_BUDGET, MAX_NOTIFY, Notice, Notified, NotifyDefer, NotifyFailure, NotifyOutcome,
    NotifyReport, NotifySkip, NotifyTo,
};
pub use module::{TopBarLink, TopBarSource};
pub use port_types::{Email, ExecResult, Rows, Statement, Value};
pub use ports::{Clock, Db, EmailSender, FileStore, HttpClient, Random, Services};
pub use render::RenderCx;
pub use reply_to::{WithReplyTo, validate_reply_to};
pub use report::ErrorReport;
pub use resend::{IDEMPOTENCY_HEADER, RESEND_ENDPOINT, ResendEmail};
pub use ui::Icon;
pub use verification::{
    Challenge, EmailOtp, StudentClaim, Verdict, VerificationMethod, VerifyContext,
};
