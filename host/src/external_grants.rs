//! Scoped one-launch external action grants (ts-0504-sg).
//!
//! A plan declares what it wants to do outside the machine (host, repository/account, effect, sign-in). The person
//! approves the list once at Start. Grants hold only for that launch, end with it, never become standing settings,
//! never expose credentials to agents/scripts, and cannot be widened by run files or task text.

use serde::{Deserialize, Serialize};

/// Kind of external side effect a plan may request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExternalEffect {
    Push,
    ApiWrite,
    Message,
}

/// One approved external grant for a single launch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExternalGrant {
    pub host: String,
    /// Repository (`owner/repo`) or account identifier the grant applies to.
    pub target: String,
    pub effect: ExternalEffect,
    /// Logical sign-in name (never a secret token value).
    pub sign_in: String,
    /// Branches allowed when `effect` is `Push`. Empty refuses every push.
    #[serde(default)]
    pub branches: Vec<String>,
}

/// Record of one external effect authorization check.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GrantCheckRecord {
    pub host: String,
    pub target: String,
    pub effect: ExternalEffect,
    pub branch: Option<String>,
    pub permitted: bool,
    pub reason: String,
}

/// Maximum number of check records kept per launch to prevent unbounded memory growth.
pub const MAX_GRANT_RECORDS: usize = 200;

/// Immutable grant set bound to one launch.
#[derive(Debug, Clone)]
pub struct GrantSet {
    launch_id: String,
    grants: Vec<ExternalGrant>,
    ended: bool,
    records: Vec<GrantCheckRecord>,
}

impl GrantSet {
    pub fn new(launch_id: String, grants: Vec<ExternalGrant>) -> Self {
        Self {
            launch_id,
            grants,
            ended: false,
            records: Vec::new(),
        }
    }

    pub fn launch_id(&self) -> &str {
        &self.launch_id
    }

    /// Ends the launch; every subsequent request is refused.
    pub fn close(&mut self) {
        self.ended = true;
    }

    pub fn records(&self) -> &[GrantCheckRecord] {
        &self.records
    }

    fn push_record(&mut self, record: GrantCheckRecord) {
        if self.records.len() >= MAX_GRANT_RECORDS {
            // Refusals go first: repeated asking must not erase what was permitted.
            let oldest_refusal = self.records.iter().position(|r| !r.permitted);
            self.records.remove(oldest_refusal.unwrap_or(0));
        }
        self.records.push(record);
    }

    /// Checks whether `(host, target, effect, branch, force)` is allowed by this launch's immutable grants.
    pub fn authorize(
        &mut self,
        host: &str,
        target: &str,
        effect: ExternalEffect,
        branch: Option<&str>,
        force: bool,
    ) -> Result<&ExternalGrant, String> {
        let host_lc = host.to_ascii_lowercase();
        let record_and_err = |this: &mut Self, msg: String| {
            this.push_record(GrantCheckRecord {
                host: host_lc.clone(),
                target: target.to_string(),
                effect,
                branch: branch.map(String::from),
                permitted: false,
                reason: msg.clone(),
            });
            Err(msg)
        };
        if self.ended {
            return record_and_err(
                self,
                format!("launch {} has ended; grant expired", self.launch_id),
            );
        }
        if force {
            return record_and_err(
                self,
                "force push is never allowed by a launch grant".to_string(),
            );
        }
        let matched = self.grants.iter().position(|g| {
            g.host.eq_ignore_ascii_case(&host_lc)
                && g.target.eq_ignore_ascii_case(target)
                && g.effect == effect
                && (effect != ExternalEffect::Push
                    || branch.is_some_and(|b| g.branches.iter().any(|allowed| allowed == b)))
        });
        match matched {
            Some(idx) => {
                self.push_record(GrantCheckRecord {
                    host: host_lc,
                    target: target.to_string(),
                    effect,
                    branch: branch.map(String::from),
                    permitted: true,
                    reason: "matched launch grant".to_string(),
                });
                Ok(&self.grants[idx])
            }
            None => record_and_err(
                self,
                format!("no launch grant covers {effect:?} on {host_lc} ({target})"),
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn push_grant() -> ExternalGrant {
        ExternalGrant {
            host: "github.com".into(),
            target: "owner/repo".into(),
            effect: ExternalEffect::Push,
            sign_in: "gh-default".into(),
            branches: vec!["feat/demo".into()],
        }
    }

    #[test]
    fn enforces_scope_branch_no_force_and_expiry() {
        let mut set = GrantSet::new("launch-1".into(), vec![push_grant()]);
        assert!(
            set.authorize(
                "github.com",
                "owner/repo",
                ExternalEffect::Push,
                Some("feat/demo"),
                false
            )
            .is_ok()
        );
        // Force push refused.
        assert!(
            set.authorize(
                "github.com",
                "owner/repo",
                ExternalEffect::Push,
                Some("feat/demo"),
                true
            )
            .is_err()
        );
        // Unnamed branch refused.
        assert!(
            set.authorize(
                "github.com",
                "owner/repo",
                ExternalEffect::Push,
                Some("main"),
                false
            )
            .is_err()
        );
        // Different repo refused.
        assert!(
            set.authorize(
                "github.com",
                "other/repo",
                ExternalEffect::Push,
                Some("feat/demo"),
                false
            )
            .is_err()
        );
        // Different effect refused.
        assert!(
            set.authorize(
                "github.com",
                "owner/repo",
                ExternalEffect::ApiWrite,
                None,
                false
            )
            .is_err()
        );
        // After launch ends, nothing is permitted.
        set.close();
        assert!(
            set.authorize(
                "github.com",
                "owner/repo",
                ExternalEffect::Push,
                Some("feat/demo"),
                false
            )
            .is_err()
        );
        assert_eq!(set.records().len(), 6);
    }

    #[test]
    fn refused_requests_cannot_push_a_permitted_one_out_of_the_record() {
        let mut set = GrantSet::new("launch-1".into(), vec![push_grant()]);
        assert!(
            set.authorize(
                "github.com",
                "owner/repo",
                ExternalEffect::Push,
                Some("feat/demo"),
                false
            )
            .is_ok()
        );
        for _ in 0..MAX_GRANT_RECORDS * 2 {
            let _ = set.authorize(
                "github.com",
                "other/repo",
                ExternalEffect::Message,
                None,
                false,
            );
        }
        assert_eq!(set.records().len(), MAX_GRANT_RECORDS);
        assert!(set.records().iter().any(|r| r.permitted));
    }
}
