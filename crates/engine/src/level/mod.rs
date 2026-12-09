//! Resource leveling (`docs/rules/TF-043-resource-leveling.md`).

#[allow(
    dead_code,
    reason = "leveling (#69) places work with these; only `period_limit` and `resource_limit` have callers until then"
)]
pub(crate) mod capacity;

#[cfg(test)]
pub(crate) mod fixture;
