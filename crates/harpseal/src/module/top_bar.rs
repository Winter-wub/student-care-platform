//! A Module's link in the back office's top bar (#240): one tap away on
//! every page, on a phone too, with a count of what waits behind it.

use std::future::Future;
use std::sync::Arc;

use async_trait::async_trait;

use crate::{AppState, CurrentStaff, ModuleRegistrar, Result};

/// What a top-bar link shows one Staff member.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TopBarLink {
    pub(crate) href: String,
    pub(crate) label: String,
    pub(crate) short: Option<String>,
    pub(crate) count: u64,
}

impl TopBarLink {
    /// A link to `href` (a path of the back office) reading `label`.
    pub fn new(href: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            href: href.into(),
            label: label.into(),
            short: None,
            count: 0,
        }
    }
    /// The label below 640 px, where the bar also holds the institution's
    /// name and the sign-out button. Unset, `label` is drawn there too.
    pub fn short_label(mut self, short: impl Into<String>) -> Self {
        self.short = Some(short.into());
        self
    }
    /// How many things wait behind the link. Zero draws no badge.
    pub fn count(mut self, count: u64) -> Self {
        self.count = count;
        self
    }
}

mod sealed {
    pub trait Sealed {}
}

/// Answers a top-bar link for the signed-in Staff member: an
/// `async fn(AppState, CurrentStaff) -> harpseal::Result<Option<TopBarLink>>`
/// or an equivalent closure (the only implementations; the trait is
/// sealed). `None` hides the link. It runs on every full-page GET of a
/// Staff member holding the link's Permission, so keep it to one query.
/// An `Err` hides the link; the page still renders.
#[async_trait]
pub trait TopBarSource: sealed::Sealed + Send + Sync {
    /// The link, or `None` for no link.
    async fn link(&self, s: AppState, staff: CurrentStaff) -> Result<Option<TopBarLink>>;
}

impl<F, Fut> sealed::Sealed for F
where
    F: Fn(AppState, CurrentStaff) -> Fut + Send + Sync,
    Fut: Future<Output = Result<Option<TopBarLink>>> + Send + 'static,
{
}

#[async_trait]
impl<F, Fut> TopBarSource for F
where
    F: Fn(AppState, CurrentStaff) -> Fut + Send + Sync,
    Fut: Future<Output = Result<Option<TopBarLink>>> + Send + 'static,
{
    async fn link(&self, s: AppState, staff: CurrentStaff) -> Result<Option<TopBarLink>> {
        (self)(s, staff).await
    }
}

/// A registered top-bar link.
#[derive(Clone)]
pub(crate) struct TopBarSpec {
    pub(crate) permission: &'static str,
    pub(crate) source: Arc<dyn TopBarSource>,
}

/// The links `staff` sees on this request, in registration order.
pub(crate) async fn links_for(s: &AppState, staff: &CurrentStaff) -> Arc<[TopBarLink]> {
    let mut out = Vec::new();
    for spec in s.deployment.top_bar() {
        if !staff.can(spec.permission) {
            continue;
        }
        if let Ok(Some(link)) = spec.source.link(s.clone(), staff.clone()).await {
            out.push(link);
        }
    }
    out.into()
}

impl ModuleRegistrar {
    /// A link in the back office's top bar, between the institution's name
    /// and the sign-out button, for Staff holding `permission`. `source`
    /// answers its label, href and count per request, or `None` to hide
    /// it (see [`TopBarSource`]). `build()` refuses an undeclared
    /// `permission` ([`crate::BuildError::UnguardedTopBarLink`]).
    ///
    /// The route behind the link is not guarded by this: register it with
    /// [`ModuleRegistrar::back_office`].
    ///
    /// ```no_run
    /// use harpseal::{AppState, CurrentStaff, ModuleRegistrar, TopBarLink};
    ///
    /// async fn inbox(_: AppState, _: CurrentStaff) -> harpseal::Result<Option<TopBarLink>> {
    ///     let waiting = 2; // one COUNT query in a real link
    ///     Ok(Some(TopBarLink::new("/admin/inbox", "Inbox").count(waiting)))
    /// }
    ///
    /// fn register(r: &mut ModuleRegistrar) {
    ///     r.top_bar_link("inbox.use", inbox);
    /// }
    /// ```
    pub fn top_bar_link(
        &mut self,
        permission: &'static str,
        source: impl TopBarSource + 'static,
    ) -> &mut Self {
        self.top_bar.push(TopBarSpec {
            permission,
            source: Arc::new(source),
        });
        self
    }
}
