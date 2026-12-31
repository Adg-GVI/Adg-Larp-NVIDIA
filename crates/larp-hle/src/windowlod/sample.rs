//! Discovery verdict for the current candidate only.
use super::{Row, Status};
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub(super) enum Stage {
    #[default]
    Membership,
    Columns,
    Owner,
    Capture,
    Type,
    Place,
    Parent,
    Radius,
    ChildOut,
    ParentOut,
    Incomplete,
    Changed,
    Material,
    NoRoom,
    NoPower,
    Accepted,
    #[cfg(feature = "monitors")]
    Unregistered,
    #[cfg(feature = "monitors")]
    Same,
}

impl From<Status> for Stage {
    fn from(value: Status) -> Self {
        match value {
            Status::Missing => Self::ChildOut,
            Status::Incomplete => Self::Incomplete,
            Status::Changed => Self::Changed,
            Status::Parent => Self::Material,
            Status::NoRoom => Self::NoRoom,
            Status::NoPower => Self::NoPower,
            Status::Eligible => Self::Accepted,
        }
    }
}

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Sample {
    pub ticket: u32,
    pub parent: u64,
    pub slots: usize,
    pub dictionary: u16,
    pub stage: Stage,
}

impl Sample {
    pub(super) fn identify(&mut self, r: &Row) {
        self.ticket = r.child.ticket;
        self.dictionary = r.child.count;
    }
}
