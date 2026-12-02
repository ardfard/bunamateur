//! Curriculum prerequisite gating: which unstarted grammar points may be started.
//!
//! Rule: a prerequisite is met when it has no grammar_points row (planned) or the user's
//! `max_srs_stage` on it is >= UNLOCK_STAGE (Guru I). Gating is a pedagogical control, not
//! an access-control boundary (placement and progress import may raise stages freely).

use std::collections::HashMap;

pub const UNLOCK_STAGE: i32 = 5;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct MissingPrereq {
    pub slug: String,
    pub title: String,
}

#[derive(Debug, Clone)]
pub struct PrereqState {
    pub title: String,
    pub max_srs_stage: i32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UnlockStatus {
    Unlocked,
    Locked { missing: Vec<MissingPrereq> },
}

impl UnlockStatus {
    pub fn is_locked(&self) -> bool {
        matches!(self, Self::Locked { .. })
    }

    pub fn missing(&self) -> &[MissingPrereq] {
        match self {
            Self::Unlocked => &[],
            Self::Locked { missing } => missing,
        }
    }
}

pub fn unlock_status(prereqs: &[String], known: &HashMap<String, PrereqState>) -> UnlockStatus {
    let missing: Vec<MissingPrereq> = prereqs
        .iter()
        .filter_map(|slug| {
            let state = known.get(slug)?; // planned (row-less) => met
            (state.max_srs_stage < UNLOCK_STAGE).then(|| MissingPrereq {
                slug: slug.clone(),
                title: state.title.clone(),
            })
        })
        .collect();
    if missing.is_empty() {
        UnlockStatus::Unlocked
    } else {
        UnlockStatus::Locked { missing }
    }
}

#[derive(Debug, Clone, Default)]
pub struct GatingContext {
    pub prereqs_by_id: HashMap<i64, Vec<String>>,
    pub states: HashMap<String, PrereqState>,
}

impl GatingContext {
    pub fn status_for(&self, grammar_id: i64) -> UnlockStatus {
        match self.prereqs_by_id.get(&grammar_id) {
            Some(prereqs) => unlock_status(prereqs, &self.states),
            None => UnlockStatus::Unlocked,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn known(entries: &[(&str, i32)]) -> HashMap<String, PrereqState> {
        entries
            .iter()
            .map(|(s, st)| {
                (
                    s.to_string(),
                    PrereqState {
                        title: format!("T-{s}"),
                        max_srs_stage: *st,
                    },
                )
            })
            .collect()
    }

    fn v(s: &[&str]) -> Vec<String> {
        s.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn all_planned_prereqs_unlock() {
        assert_eq!(
            unlock_status(&v(&["masu-form", "hoshii"]), &known(&[])),
            UnlockStatus::Unlocked
        );
    }

    #[test]
    fn empty_prereqs_unlock() {
        assert_eq!(
            unlock_status(&[], &known(&[("a", 0)])),
            UnlockStatus::Unlocked
        );
    }

    #[test]
    fn guru_threshold() {
        assert!(unlock_status(&v(&["a"]), &known(&[("a", 4)])).is_locked());
        assert_eq!(
            unlock_status(&v(&["a"]), &known(&[("a", 5)])),
            UnlockStatus::Unlocked
        );
        assert_eq!(
            unlock_status(&v(&["a"]), &known(&[("a", 12)])),
            UnlockStatus::Unlocked
        );
    }

    #[test]
    fn mixed_lists_only_unmet_in_order() {
        let s = unlock_status(&v(&["planned", "b", "a"]), &known(&[("a", 0), ("b", 1)]));
        let slugs: Vec<&str> = s.missing().iter().map(|m| m.slug.as_str()).collect();
        assert_eq!(slugs, vec!["b", "a"]);
        assert_eq!(s.missing()[0].title, "T-b");
    }

    #[test]
    fn context_unknown_id_unlocked() {
        assert_eq!(
            GatingContext::default().status_for(42),
            UnlockStatus::Unlocked
        );
    }
}
