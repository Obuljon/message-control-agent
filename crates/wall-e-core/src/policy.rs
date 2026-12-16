use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::ids::{AccountId, ChatId, IdentityId};
use crate::models::ConsentStatus;
use crate::value_objects::UtcTimestamp;
use crate::{DomainError, DomainResult};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AutomationOperation {
    ManualSend,
    AutomatedSend,
    AiContext,
    NotifyOwner,
    NotifyAuthorizedRecipient,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AutomationMode {
    Review,
    #[serde(alias = "boundedauto")]
    BoundedAuto,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TargetScope {
    pub account_id: AccountId,
    pub chat_id: ChatId,
    pub recipient_id: IdentityId,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatPolicy {
    pub target: TargetScope,
    pub enabled: bool,
    pub mode: AutomationMode,
    pub consent_status: ConsentStatus,
    pub policy_generation: u64,
    pub allowed_operations: BTreeSet<AutomationOperation>,
    pub updated_at: UtcTimestamp,
}

impl ChatPolicy {
    pub fn default_denied(target: TargetScope, updated_at: UtcTimestamp) -> Self {
        Self {
            target,
            enabled: false,
            mode: AutomationMode::Review,
            consent_status: ConsentStatus::Pending,
            policy_generation: 0,
            allowed_operations: BTreeSet::new(),
            updated_at,
        }
    }

    pub fn authorize(&self, request: &PermissionRequest) -> DomainResult<AuthorizedAction> {
        if self.target != request.target {
            return Err(DomainError::PermissionDenied {
                reason: "account, chat or recipient scope does not match",
            });
        }
        if self.policy_generation != request.expected_generation {
            return Err(DomainError::PermissionDenied { reason: "policy generation is stale" });
        }
        if !self.enabled {
            return Err(DomainError::PermissionDenied { reason: "automation is disabled" });
        }
        if self.consent_status != ConsentStatus::Granted {
            return Err(DomainError::PermissionDenied {
                reason: "required consent is not granted",
            });
        }
        if !request.platform_capability {
            return Err(DomainError::PermissionDenied {
                reason: "platform capability is not verified",
            });
        }
        if !self.allowed_operations.contains(&request.operation) {
            return Err(DomainError::PermissionDenied {
                reason: "operation is not allowed by policy",
            });
        }
        Ok(AuthorizedAction {
            target: request.target.clone(),
            operation: request.operation,
            policy_generation: self.policy_generation,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PermissionRequest {
    pub target: TargetScope,
    pub operation: AutomationOperation,
    pub expected_generation: u64,
    pub platform_capability: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthorizedAction {
    pub target: TargetScope,
    pub operation: AutomationOperation,
    pub policy_generation: u64,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::{AccountId, ChatId, IdentityId};

    fn target() -> TargetScope {
        TargetScope {
            account_id: AccountId::new("account-1").unwrap(),
            chat_id: ChatId::new("chat-1").unwrap(),
            recipient_id: IdentityId::new("recipient-1").unwrap(),
        }
    }

    #[test]
    fn default_policy_denies_everything() {
        let timestamp = crate::UtcTimestamp::parse("2026-12-06T00:00:00Z").unwrap();
        let policy = ChatPolicy::default_denied(target(), timestamp);
        let request = PermissionRequest {
            target: policy.target.clone(),
            operation: AutomationOperation::AutomatedSend,
            expected_generation: 0,
            platform_capability: true,
        };

        assert!(policy.authorize(&request).is_err());
    }

    #[test]
    fn policy_rejects_wrong_recipient_even_when_enabled() {
        let timestamp = crate::UtcTimestamp::parse("2026-12-06T00:00:00Z").unwrap();
        let mut policy = ChatPolicy::default_denied(target(), timestamp);
        policy.enabled = true;
        policy.consent_status = ConsentStatus::Granted;
        policy.allowed_operations.insert(AutomationOperation::AutomatedSend);
        let request = PermissionRequest {
            target: TargetScope {
                recipient_id: IdentityId::new("other-recipient").unwrap(),
                ..policy.target.clone()
            },
            operation: AutomationOperation::AutomatedSend,
            expected_generation: 0,
            platform_capability: true,
        };

        assert!(policy.authorize(&request).is_err());
    }

    #[test]
    fn policy_rejects_stale_generation_and_unknown_capability() {
        let timestamp = crate::UtcTimestamp::parse("2026-12-06T00:00:00Z").unwrap();
        let mut policy = ChatPolicy::default_denied(target(), timestamp);
        policy.enabled = true;
        policy.consent_status = ConsentStatus::Granted;
        policy.allowed_operations.insert(AutomationOperation::AutomatedSend);

        let stale = PermissionRequest {
            target: policy.target.clone(),
            operation: AutomationOperation::AutomatedSend,
            expected_generation: 1,
            platform_capability: true,
        };
        assert!(matches!(
            policy.authorize(&stale),
            Err(DomainError::PermissionDenied { reason: "policy generation is stale" })
        ));

        let unknown_capability =
            PermissionRequest { expected_generation: 0, platform_capability: false, ..stale };
        assert!(matches!(
            policy.authorize(&unknown_capability),
            Err(DomainError::PermissionDenied { reason: "platform capability is not verified" })
        ));
    }
}
