//! What a run is of: a saved project, a tune someone tries out, or a file run from a terminal.

use std::fmt;

use zonk_store::ProjectId;
use zonk_wire::api::PageId;

/// What a run is of. Only a saved project has a log, and one page tries one tune at a time.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RunOf {
    /// A saved project.
    Project(ProjectId),
    /// A tune that a page tries out in the tune grid.
    Tune(PageId),
    /// A project file run with `zonk run`, which runs alone.
    Terminal,
}

impl RunOf {
    /// The saved project it is, if it is one.
    #[must_use]
    pub const fn project(&self) -> Option<&ProjectId> {
        match self {
            Self::Project(id) => Some(id),
            Self::Tune(_) | Self::Terminal => None,
        }
    }
}

/// How the run is named in Zonk's own log and in the list of runs that pages get.
impl fmt::Display for RunOf {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Project(id) => f.write_str(id.as_str()),
            Self::Tune(page) => write!(f, "tune:{page}"),
            Self::Terminal => f.write_str("terminal"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_kind_of_run_is_named_as_it_always_was() {
        let id: ProjectId = "0123456789abcdef0123456789abcdef".parse().unwrap();
        let project = RunOf::Project(id.clone());
        assert_eq!(project.to_string(), "0123456789abcdef0123456789abcdef");
        assert_eq!(project.project(), Some(&id));
        let tune = RunOf::Tune("mine".parse().unwrap());
        assert_eq!(tune.to_string(), "tune:mine");
        assert_eq!(tune.project(), None);
        assert_eq!(RunOf::Terminal.to_string(), "terminal");
        assert_eq!(RunOf::Terminal.project(), None);
    }

    #[test]
    fn a_tune_is_never_taken_for_a_project_or_another_page_s_tune() {
        let mine = RunOf::Tune("mine".parse().unwrap());
        let yours = RunOf::Tune("yours".parse().unwrap());
        assert_ne!(mine, yours);
        assert_ne!(mine, RunOf::Terminal);
        let id: ProjectId = "0123456789abcdef0123456789abcdef".parse().unwrap();
        assert_ne!(mine, RunOf::Project(id));
    }
}
