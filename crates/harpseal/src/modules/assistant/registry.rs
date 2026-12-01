//! Everything the Modules gave the Assistant, merged and checked at
//! `build()`.

use super::action::AssistantAction;
use super::data::AssistantTool;
use super::help::{Contrib, HelpArticle};
use crate::error::BuildError;

/// The merged contributions, kept in the Deployment's registry.
#[derive(Debug, Clone, Default)]
pub(crate) struct Registered {
    /// (module, article), in registration order.
    pub(crate) help: Vec<(&'static str, HelpArticle)>,
    /// (module, tool), in registration order.
    pub(crate) tools: Vec<(&'static str, AssistantTool)>,
    /// (module, action), in registration order.
    pub(crate) actions: Vec<(&'static str, AssistantAction)>,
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
        for t in c.tools {
            let refuse = |reason: &str| BuildError::InvalidHelpArticle {
                module,
                id: t.name.into(),
                reason: reason.into(),
            };
            if let Some(reason) = t.problem() {
                return Err(refuse(reason));
            }
            if self.tools.iter().any(|(_, u)| u.name == t.name) {
                return Err(refuse("tool name is registered twice"));
            }
            self.tools.push((module, t));
        }
        for a in c.actions {
            let as_tool = AssistantTool {
                name: a.name,
                permission: a.permission,
                description: a.description,
                parameters: a.parameters.clone(),
                handler: std::sync::Arc::new(NoTool),
            };
            let refuse = |reason: &str| BuildError::InvalidHelpArticle {
                module,
                id: a.name.into(),
                reason: reason.into(),
            };
            if let Some(reason) = as_tool.problem() {
                return Err(refuse(reason));
            }
            let taken = self.tools.iter().any(|(_, t)| t.name == a.name)
                || self.actions.iter().any(|(_, b)| b.name == a.name);
            if taken {
                return Err(refuse("tool name is registered twice"));
            }
            self.actions.push((module, a));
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
        let tools = self.tools.iter().map(|(m, t)| (*m, t.name, t.permission));
        let actions = self.actions.iter().map(|(m, a)| (*m, a.name, a.permission));
        for (module, name, permission) in tools.chain(actions) {
            if !known(permission) {
                return Err(BuildError::InvalidHelpArticle {
                    module,
                    id: name.into(),
                    reason: format!("unknown permission `{permission}`"),
                });
            }
        }
        Ok(())
    }
}

/// Stands in for an action's handler while its name and schema are
/// checked like a tool's; never runs.
struct NoTool;

#[async_trait::async_trait]
impl super::data::ToolHandler for NoTool {
    async fn call(
        &self,
        _: &super::data::ToolContext,
        _: &serde_json::Value,
    ) -> crate::Result<super::data::ToolOutput> {
        Err(crate::Error::Invalid("never runs".into()))
    }
}
