#[expect(
    dead_code,
    reason = "nothing in this crate emits completion trace events"
)]
pub(crate) const COMPLETION: &str = "completion";
