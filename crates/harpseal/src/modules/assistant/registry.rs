//! Everything the Modules gave the Assistant, merged and checked at
//! `build()`.

use super::help::{Contrib, HelpArticle};
use crate::error::BuildError;

/// The merged contributions, kept in the Deployment's registry.
#[derive(Debug, Clone, Default)]
pub(crate) struct Registered {
    /// (module, article), in registration order.
    pub(crate) help: Vec<(&'static str, HelpArticle)>,
}

impl Registered {
    /// Adds one Module's contributions; an id used twice is refused.
    pub(crate) fn absorb(&mut self, module: &'static str, c: Contrib) -> Result<(), BuildError> {
        for a in c.help {
            let refuse = |reason: &str| BuildError::InvalidHelpArticle {
                module,
                id: a.id.clone(),
                reason: reason.into(),
            };
            if let Some(reason) = a.problem() {
                return Err(refuse(reason));
            }
            if self.help.iter().any(|(_, b)| b.id == a.id) {
                return Err(refuse("id is registered twice"));
            }
            self.help.push((module, a));
        }
        Ok(())
    }

    /// Checks that need every Module's Permissions.
    pub(crate) fn check(&self, known: impl Fn(&str) -> bool) -> Result<(), BuildError> {
        for (module, a) in &self.help {
            if let Some(p) = a.permission.filter(|p| !known(p)) {
                return Err(BuildError::InvalidHelpArticle {
                    module,
                    id: a.id.clone(),
                    reason: format!("unknown permission `{p}`"),
                });
            }
        }
        Ok(())
    }
}
