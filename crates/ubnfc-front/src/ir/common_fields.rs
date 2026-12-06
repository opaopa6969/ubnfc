use super::{AstField, AstType, ValueType};
use std::collections::{BTreeMap, BTreeSet};

/// Traverse transparent unions in declaration order, retaining each record once.
pub(crate) fn concrete_variants<'a>(
    types: &BTreeMap<&str, &'a AstType>,
    family: &'a AstType,
) -> Option<Vec<&'a AstType>> {
    if !matches!(family, AstType::TransparentUnion { .. }) {
        return None;
    }
    let mut pending = vec![(family, false)];
    let mut active = BTreeSet::new();
    let mut visited = BTreeSet::new();
    let mut records = Vec::new();
    while let Some((ty, exiting)) = pending.pop() {
        let id = ty.id();
        if exiting {
            active.remove(id);
            visited.insert(id);
        } else if !visited.contains(id) {
            match ty {
                AstType::Record { .. } => {
                    visited.insert(id);
                    records.push(ty);
                }
                AstType::TransparentUnion { variants, .. } if active.insert(id) => {
                    pending.push((ty, true));
                    for variant in variants.iter().rev() {
                        pending.push((types.get(variant.as_str()).copied()?, false));
                    }
                }
                _ => return None,
            }
        }
    }
    (!records.is_empty()).then_some(records)
}

impl AstField {
    pub(crate) fn satisfies_common_field(&self, contract: &Self) -> bool {
        if self.name != contract.name || self.cardinality != contract.cardinality {
            return false;
        }
        if self.value_type == contract.value_type {
            return true;
        }
        let (ValueType::Mixed { members: actual }, ValueType::Mixed { members: shared }) =
            (&self.value_type, &contract.value_type)
        else {
            return false;
        };
        // Java uses Object only for a true mixed field; Rust's borrowed representation also
        // distinguishes nullable scalars. Preserve both representations when joining members.
        actual
            .iter()
            .filter(|v| !matches!(v, ValueType::Null {}))
            .count()
            > 1
            && actual.contains(&ValueType::Null {}) == shared.contains(&ValueType::Null {})
            && actual.iter().all(|member| shared.contains(member))
    }
}
