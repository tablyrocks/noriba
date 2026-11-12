use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ProjectId(Uuid);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TerminalId(Uuid);

impl ProjectId {
    // A `Default` impl would return the nil UUID, which is misleading for
    // an opaque id type meant to always be freshly generated.
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        Self(Uuid::new_v4())
    }
    #[allow(dead_code)] // exercised by tests; real callers land in later P3 tasks
    pub fn as_u128(self) -> u128 {
        self.0.as_u128()
    }
    pub fn from_uuid(u: Uuid) -> Self {
        Self(u)
    }
    pub fn into_uuid(self) -> Uuid {
        self.0
    }
}
impl TerminalId {
    #[allow(dead_code)] // constructed by later P3 tasks (AppState session spawn)
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        Self(Uuid::new_v4())
    }
    #[allow(dead_code)] // exercised by tests; real callers land in later P3 tasks
    pub fn as_u128(self) -> u128 {
        self.0.as_u128()
    }
    pub const fn from_uuid(u: Uuid) -> Self {
        Self(u)
    }
    pub fn into_uuid(self) -> Uuid {
        self.0
    }
}

impl std::fmt::Display for TerminalId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl std::str::FromStr for TerminalId {
    type Err = uuid::Error;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        s.parse::<Uuid>().map(Self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fresh_ids_are_distinct() {
        assert_ne!(ProjectId::new().as_u128(), ProjectId::new().as_u128());
        assert_ne!(TerminalId::new().as_u128(), TerminalId::new().as_u128());
    }
    #[test]
    fn ids_are_copy() {
        let a = ProjectId::new();
        let _b = a;
        let _c = a;
    }
    #[test]
    fn round_trip_through_uuid() {
        let orig = ProjectId::new();
        let round = ProjectId::from_uuid(orig.into_uuid());
        assert_eq!(orig, round);
    }
}
