use std::path::PathBuf;
use std::time::SystemTime;

#[derive(Debug, Clone, PartialEq)]
pub struct CrashPair {
    pub timestamp: SystemTime,
    pub json_path: PathBuf,
    pub dmp_path: Option<PathBuf>,
}

pub fn compute_rotation(
    mut pairs: Vec<CrashPair>,
    retention_count: usize,
) -> (Vec<CrashPair>, Vec<CrashPair>) {
    pairs.sort_by_key(|p| std::cmp::Reverse(p.timestamp));
    let n = retention_count.min(pairs.len());
    let drop = pairs.split_off(n);
    (pairs, drop)
}
