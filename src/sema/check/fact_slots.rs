use super::{ArenaProgram, ExprId, FxHashMap, Span};

#[derive(Clone, Debug, Default)]
pub(super) struct SlotRows {
    spans: Vec<Span>,
    by_span: FxHashMap<Span, u32>,
    by_expr: Vec<u32>,
}

impl SlotRows {
    fn collect(program: &ArenaProgram, prefix: Option<&Self>) -> Self {
        let first_expr = prefix.map_or(0, |rows| rows.by_expr.len());
        let first_slot = prefix.map_or(0, |rows| rows.spans.len());
        let mut rows = Self::default();
        rows.by_expr.reserve(program.arena.expr_tags.len() - first_expr);
        for index in first_expr..program.arena.expr_tags.len() {
            crate::runtime::process::preparation_checkpoint();
            let span = program.arena.expr_span(ExprId::from_index(index));
            let slot = prefix.and_then(|base| base.by_span.get(&span)).copied().unwrap_or_else(|| {
                *rows.by_span.entry(span).or_insert_with(|| {
                    let slot = u32::try_from(first_slot + rows.spans.len()).expect("expression fact slot overflow");
                    rows.spans.push(span);
                    slot
                })
            });
            rows.by_expr.push(slot);
        }
        rows
    }

    pub(super) fn for_program(program: &ArenaProgram) -> Self {
        Self::collect(program, None)
    }
}

#[derive(Clone, Debug, Default)]
pub(super) struct FactSlots {
    prefix: Option<std::sync::Arc<SlotRows>>,
    local: SlotRows,
}

impl FactSlots {
    pub(super) fn new(program: &ArenaProgram) -> Self {
        Self { prefix: None, local: SlotRows::for_program(program) }
    }

    pub(super) fn extending(program: &ArenaProgram, prefix: std::sync::Arc<SlotRows>) -> Self {
        Self { local: SlotRows::collect(program, Some(&prefix)), prefix: Some(prefix) }
    }

    fn has_expressions(&self) -> bool {
        !self.local.by_expr.is_empty() || self.prefix.as_ref().is_some_and(|base| !base.by_expr.is_empty())
    }

    pub(super) fn for_expr(&self, id: ExprId) -> usize {
        let mut index = id.index();
        if let Some(base) = &self.prefix {
            if let Some(slot) = base.by_expr.get(index) { return *slot as usize; }
            index -= base.by_expr.len();
        }
        self.local.by_expr[index] as usize
    }

    fn span(&self, mut slot: usize) -> &Span {
        if let Some(base) = &self.prefix {
            if let Some(span) = base.spans.get(slot) { return span; }
            slot -= base.spans.len();
        }
        &self.local.spans[slot]
    }

    pub(super) fn for_span(&self, span: &Span) -> Option<usize> {
        self.local.by_span.get(span).or_else(|| self.prefix.as_ref()?.by_span.get(span)).map(|&slot| slot as usize)
    }
}

pub(super) fn span_order_key(span: Span) -> u128 {
    ((span.source_id.raw() as u128) << 64) | ((span.start() as u128) << 32) | ((span.end() - span.start()) as u128)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct TypeId(u32);

#[derive(Clone, Copy, Debug)]
struct TypeFlags {
    module: bool,
    inference: bool,
    deep: bool,
}

#[derive(Clone, Debug, Default)]
struct TypeTable {
    entries: Vec<(super::Type, TypeFlags)>,
    scalars: [Option<TypeId>; 23],
    by_hash: FxHashMap<u64, Vec<TypeId>>,
}

impl TypeTable {
    fn get(&self, id: TypeId) -> &super::Type { &self.entries[id.0 as usize].0 }

    fn flags(&self, id: TypeId) -> TypeFlags { self.entries[id.0 as usize].1 }

    fn intern(&mut self, ty: super::Type) -> TypeId {
        use std::hash::{Hash, Hasher};
        let scalar = match &ty {
            super::Type::Any => Some(0), super::Type::Unknown => Some(1), super::Type::Invalid => Some(2),
            super::Type::Null => Some(3), super::Type::Bool => Some(4), super::Type::Int => Some(5),
            super::Type::UInt => Some(6), super::Type::Float => Some(7), super::Type::Duration => Some(8),
            super::Type::Str => Some(9), super::Type::Bytes => Some(10), super::Type::Digest => Some(11),
            super::Type::Regex => Some(12), super::Type::Path => Some(13), super::Type::ErasedRecord => Some(14),
            super::Type::DynamicModule => Some(15), super::Type::Status => Some(16), super::Type::EnvPathList => Some(17),
            super::Type::Error => Some(18), super::Type::ProcessError => Some(19), super::Type::Command => Some(20),
            super::Type::Unit => Some(21), super::Type::FsTree => Some(22),
            _ => None,
        };
        if let Some(index) = scalar {
            if let Some(id) = self.scalars[index] { return id; }
            let flags = TypeFlags { module: false, inference: false, deep: false };
            let id = TypeId(u32::try_from(self.entries.len()).expect("type table overflow"));
            self.entries.push((ty, flags));
            self.scalars[index] = Some(id);
            return id;
        }
        let mut hasher = rustc_hash::FxHasher::default();
        std::mem::discriminant(&ty).hash(&mut hasher);
        match &ty {
            super::Type::Inference(id) => id.hash(&mut hasher),
            super::Type::SchemeCallable(id) => id.hash(&mut hasher),
            super::Type::Function(kind) => kind.hash(&mut hasher),
            super::Type::ErrorFamily(name) | super::Type::ErrorFacet(name) | super::Type::Tag(name) => name.hash(&mut hasher),
            super::Type::ErrorVariant { family, variant } => { family.hash(&mut hasher); variant.hash(&mut hasher); }
            super::Type::Record(fields) => for name in fields.keys() { name.hash(&mut hasher); },
            _ => {}
        }
        ty.for_each_child(|child| std::mem::discriminant(child).hash(&mut hasher));
        let hash = hasher.finish();
        if let Some(id) = self.by_hash.get(&hash).and_then(|ids| ids.iter().copied().find(|&id| {
            let stored = self.get(id);
            stored == &ty && (!self.flags(id).module || same_module_origins(stored, &ty))
        })) { return id; }
        let summary = ty.summary();
        let flags = TypeFlags { module: summary.module, inference: summary.inference, deep: summary.walk_height > crate::sema::constraints::MAX_TYPE_DEPTH };
        let id = TypeId(u32::try_from(self.entries.len()).expect("type table overflow"));
        self.entries.push((ty, flags));
        self.by_hash.entry(hash).or_default().push(id);
        id
    }
}

/// The caller has compared the structural types. Fact pooling must also keep
/// the origin of every module node: the checker still needs the import or
/// declaration identity even though type equality and images don't use it.
fn same_module_origins(left: &super::Type, right: &super::Type) -> bool {
    use super::Type;
    use crate::sema::types::Composite;
    let mut left_nodes: smallvec::SmallVec<[&Type; 8]> = smallvec::smallvec![left];
    let mut right_nodes: smallvec::SmallVec<[&Type; 8]> = smallvec::smallvec![right];
    while let Some(left) = left_nodes.pop() {
        let Some(right) = right_nodes.pop() else { return false; };
        if std::ptr::eq(left, right) || !left.summary().module { continue; }
        match (left, right) {
            (Type::Module(a), Type::Module(b)) => {
                if Composite::ptr_eq(a, b) { continue; }
                if a.origin != b.origin { return false; }
            }
            (Type::Record(a), Type::Record(b)) if Composite::ptr_eq(a, b) => continue,
            (Type::Callable(a), Type::Callable(b)) if Composite::ptr_eq(a, b) => continue,
            _ => {}
        }
        left.for_each_child(|child| left_nodes.push(child));
        right.for_each_child(|child| right_nodes.push(child));
        if left_nodes.len() != right_nodes.len() { return false; }
    }
    right_nodes.is_empty()
}

#[derive(Clone, Debug, Default)]
pub(super) struct ExpressionTypes {
    slots: std::sync::Arc<FactSlots>,
    values: Vec<Option<TypeId>>,
    types: TypeTable,
    first_slot: usize,
    touched: Vec<u64>,
    active: Vec<u32>,
    other: std::collections::BTreeMap<Span, TypeId>,
}

impl ExpressionTypes {
    pub(super) fn attach(&mut self, slots: std::sync::Arc<FactSlots>) {
        let existing = std::mem::take(self).into_map();
        self.slots = slots;
        for (span, ty) in existing { self.insert(span, ty); }
    }

    pub(super) fn get(&self, span: &Span) -> Option<&super::Type> {
        match self.slots.for_span(span) {
            Some(slot) => self.value(slot),
            None => self.other.get(span).map(|&id| self.types.get(id)),
        }
    }

    pub(super) fn get_expr(&self, program: &ArenaProgram, id: ExprId) -> Option<&super::Type> {
        if !self.slots.has_expressions() { return self.get(&program.arena.expr_span(id)); }
        self.value(self.slots.for_expr(id))
    }

    fn value_id(&self, slot: usize) -> Option<TypeId> {
        slot.checked_sub(self.first_slot).and_then(|index| self.values.get(index)).and_then(|value| *value)
    }

    fn value(&self, slot: usize) -> Option<&super::Type> {
        self.value_id(slot).map(|id| self.types.get(id))
    }

    fn insert_slot(&mut self, slot: usize, ty: super::Type) {
        if self.values.is_empty() {
            self.first_slot = slot;
        } else if slot < self.first_slot {
            let growth = (self.first_slot - slot).max(self.values.len()).min(self.first_slot);
            let mut values = vec![None; growth];
            values.append(&mut self.values);
            self.values = values;
            self.first_slot -= growth;
        }
        let index = slot - self.first_slot;
        if index >= self.values.len() { self.values.resize(index + 1, None); }
        let word = slot / 64;
        if word >= self.touched.len() { self.touched.resize(word + 1, 0); }
        let bit = 1u64 << (slot % 64);
        if self.touched[word] & bit == 0 {
            self.touched[word] |= bit;
            self.active.push(u32::try_from(slot).expect("expression fact slot overflow"));
        }
        let id = self.types.intern(ty);
        self.values[index] = Some(id);
    }

    pub(super) fn insert_expr(&mut self, program: &ArenaProgram, id: ExprId, ty: super::Type) {
        if !self.slots.has_expressions() { self.insert(program.arena.expr_span(id), ty); return; }
        self.insert_slot(self.slots.for_expr(id), ty);
    }

    pub(super) fn insert(&mut self, span: Span, ty: super::Type) {
        match self.slots.for_span(&span) {
            Some(slot) => self.insert_slot(slot, ty),
            None => { let id = self.types.intern(ty); self.other.insert(span, id); },
        }
    }

    pub(super) fn remove(&mut self, span: &Span) {
        match self.slots.for_span(span) {
            Some(slot) => { if let Some(value) = slot.checked_sub(self.first_slot).and_then(|index| self.values.get_mut(index)) { *value = None; } },
            None => { self.other.remove(span); },
        }
    }

    pub(super) fn iter(&self) -> impl Iterator<Item = (&Span, &super::Type)> {
        let mut pairs: Vec<_> = self.active.iter().filter_map(|&slot| {
            let index = slot as usize;
            self.value(index).map(|value| (self.slots.span(index), value))
        }).chain(self.other.iter().map(|(span, &id)| (span, self.types.get(id)))).collect();
        pairs.sort_unstable_by_key(|(span, _)| **span);
        pairs.into_iter()
    }

    fn needs_finalization(&self, id: TypeId) -> bool {
        let flags = self.types.flags(id);
        flags.inference || flags.deep
    }

    pub(super) fn for_each_sorted_inference_mut(&mut self, mut visit: impl FnMut(&Span, &mut super::Type)) {
        let mut order: Vec<_> = self.active.iter().filter_map(|&slot| {
            let index = slot as usize;
            let id = self.value_id(index)?;
            self.needs_finalization(id).then_some((*self.slots.span(index), Some(index)))
        }).chain(self.other.iter().filter(|&(_, &id)| self.needs_finalization(id)).map(|(&span, _)| (span, None))).collect();
        order.sort_unstable_by_key(|(span, _)| *span);
        for (span, slot) in order {
            let id = match slot {
                Some(slot) => self.values[slot - self.first_slot],
                None => self.other.get(&span).copied(),
            }.expect("sorted expression fact remains present");
            let mut ty = self.types.get(id).clone();
            visit(&span, &mut ty);
            let replacement = self.types.intern(ty);
            match slot {
                Some(slot) => self.values[slot - self.first_slot] = Some(replacement),
                None => { self.other.insert(span, replacement); }
            }
        }
    }

    pub(super) fn retain(&mut self, mut keep: impl FnMut(&Span, &super::Type) -> bool) {
        for &slot in &self.active {
            let index = slot as usize;
            let value = &mut self.values[index - self.first_slot];
            if value.is_some_and(|id| !keep(self.slots.span(index), self.types.get(id))) { *value = None; }
        }
        self.other.retain(|span, id| keep(span, self.types.get(*id)));
    }

    pub(super) fn into_map(self) -> std::collections::BTreeMap<Span, super::Type> {
        let mut pairs = Vec::with_capacity(self.active.len() + self.other.len());
        for slot in self.active {
            let index = slot as usize;
            if let Some(id) = self.values[index - self.first_slot] { pairs.push((*self.slots.span(index), id)); }
        }
        pairs.extend(self.other);
        pairs.sort_unstable_by_key(|(span, _)| span_order_key(*span));
        let mut counts = vec![0usize; self.types.entries.len()];
        for &(_, id) in &pairs { counts[id.0 as usize] += 1; }
        let mut entries = self.types.entries;
        pairs.into_iter().map(|(span, id)| {
            let index = id.0 as usize;
            counts[index] -= 1;
            let ty = if counts[index] == 0 {
                std::mem::replace(&mut entries[index].0, super::Type::Invalid)
            } else {
                entries[index].0.clone()
            };
            (span, ty)
        }).collect()
    }

}

#[derive(Clone, Debug, Default)]
pub(super) struct ExpressionSpans {
    slots: std::sync::Arc<FactSlots>,
    bits: Vec<u64>,
    other: std::collections::BTreeSet<Span>,
}

impl ExpressionSpans {
    pub(super) fn attach(&mut self, slots: std::sync::Arc<FactSlots>) {
        let existing = std::mem::take(self).into_set();
        self.slots = slots;
        for span in existing { self.insert(span); }
    }

    pub(super) fn insert(&mut self, span: Span) -> bool {
        match self.slots.for_span(&span) {
            Some(slot) => {
                let word = slot / 64;
                if word >= self.bits.len() { self.bits.resize(word + 1, 0); }
                let bit = 1u64 << (slot % 64);
                let inserted = self.bits[word] & bit == 0;
                self.bits[word] |= bit;
                inserted
            }
            None => self.other.insert(span),
        }
    }

    fn contains_slot(&self, slot: usize) -> bool {
        self.bits.get(slot / 64).is_some_and(|word| word & (1u64 << (slot % 64)) != 0)
    }

    pub(super) fn contains(&self, span: &Span) -> bool {
        if self.bits.is_empty() { return self.other.contains(span); }
        self.slots.for_span(span).map_or_else(|| self.other.contains(span), |slot| self.contains_slot(slot))
    }

    pub(super) fn contains_expr(&self, id: ExprId, span: &Span) -> bool {
        if !self.slots.has_expressions() { return self.other.contains(span); }
        self.contains_slot(self.slots.for_expr(id))
    }

    pub(super) fn into_set(self) -> std::collections::BTreeSet<Span> {
        let mut spans = Vec::new();
        for (word, &bits) in self.bits.iter().enumerate() {
            let mut remaining = bits;
            while remaining != 0 {
                let bit = remaining.trailing_zeros() as usize;
                spans.push(*self.slots.span(word * 64 + bit));
                remaining &= remaining - 1;
            }
        }
        spans.extend(self.other);
        spans.sort_unstable();
        spans.into_iter().collect()
    }
}


#[cfg(test)]
impl std::ops::Index<&Span> for ExpressionTypes {
    type Output = super::Type;
    fn index(&self, span: &Span) -> &Self::Output { self.get(span).expect("expression type not found") }
}

#[cfg(test)]
impl ExpressionTypes {
    pub(super) fn len(&self) -> usize {
        self.active.iter().filter(|&&slot| self.value(slot as usize).is_some()).count() + self.other.len()
    }
}

#[cfg(test)]
impl From<std::collections::BTreeMap<Span, super::Type>> for ExpressionTypes {
    fn from(other: std::collections::BTreeMap<Span, super::Type>) -> Self {
        let mut result = Self::default();
        for (span, ty) in other { result.insert(span, ty); }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::source::SourceId;
    use crate::syntax::arena::ArenaExprKind;
    use crate::syntax::parser::Parser;

    #[test]
    fn interned_type_flags_and_distinct_inference_identities() {
        use super::super::Type;
        let mut constraints = crate::sema::constraints::TypeConstraints::default();
        let span = Span::new(SourceId::new(0), 1, 2);
        let first = constraints.fresh(span);
        let second = constraints.fresh(span);
        let values = [
            Type::Int,
            Type::List(Box::new(Type::Any)),
            Type::Result(Box::new(first.clone()), Box::new(Type::Invalid)),
            Type::Result(Box::new(second.clone()), Box::new(Type::Invalid)),
        ];
        let mut table = TypeTable::default();
        let ids: Vec<_> = values.iter().cloned().map(|ty| table.intern(ty)).collect();
        assert_ne!(ids[2], ids[3]);
        for (ty, id) in values.into_iter().zip(ids) {
            let flags = table.flags(id);
            assert_eq!(table.get(id), &ty);
            assert_eq!(flags.inference, ty.contains_inference());
            assert_eq!(table.intern(ty), id);
        }
        let mut too_deep = Type::Int;
        for _ in 0..=crate::sema::constraints::MAX_TYPE_DEPTH { too_deep = Type::List(Box::new(too_deep)); }
        let deep = table.intern(too_deep);
        assert!(table.flags(deep).deep && !table.flags(deep).inference);
        let shallow = table.intern(Type::List(Box::new(Type::Int)));
        assert!(!table.flags(shallow).deep);
    }

    #[test]
    fn structurally_equal_facts_keep_each_module_origin() {
        use crate::sema::types::{ModuleOrigin, ModuleType, Type};
        use crate::symbol::{Name, SymbolOwner};
        SymbolOwner::new().with_current(|| {
            let module = |origin| Type::Module(ModuleType::exact(Default::default()).with_origin(origin).into());
            let first = ModuleOrigin::Static(Name::intern("first"));
            let second = ModuleOrigin::Static(Name::intern("second"));
            let contract = ModuleOrigin::Contract(crate::syntax::arena::TypeDefId::from_index(0));
            let origins = [ModuleOrigin::Unknown, first.clone(), second.clone(), contract];
            let mut table = TypeTable::default();
            let mut plain = None;
            let mut ids = Vec::new();
            for origin in origins {
                let value = module(origin.clone());
                let previous = plain.get_or_insert_with(|| value.clone());
                assert_eq!(*previous, value, "origin doesn't change language type equality");
                let id = table.intern(value);
                assert!(!ids.contains(&id));
                assert!(matches!(table.get(id), Type::Module(module) if module.origin == origin));
                assert_eq!(table.intern(module(origin.clone())), id);
                let nested = Type::List(Box::new(module(origin.clone())));
                let nested_id = table.intern(nested.clone());
                assert!(!ids.contains(&nested_id));
                assert!(matches!(table.get(nested_id), Type::List(item)
                    if matches!(item.as_ref(), Type::Module(module) if module.origin == origin)));
                assert_eq!(table.intern(nested), nested_id);
                ids.extend([id, nested_id]);
            }

            // A bucket collision and even the set of origins are not enough
            // to pool facts. Compare origins at the same positions.
            let positioned = |left, right| Type::List(Box::new(Type::Record(
                [(Name::intern("left"), module(left)), (Name::intern("right"), module(right))]
                    .into_iter().collect::<std::collections::BTreeMap<_, _>>().into(),
            )));
            let first_left = positioned(first.clone(), second.clone());
            let second_left = positioned(second, first);
            assert_eq!(first_left, second_left);
            assert_ne!(table.intern(first_left), table.intern(second_left));
        });
    }

    #[test]
    fn scalar_ids_preserve_flags_and_shared_output_types() {
        use super::super::Type;
        let mut table = TypeTable::default();
        for ty in [Type::Any, Type::Unknown, Type::Invalid, Type::Null, Type::Bool, Type::Int, Type::UInt,
            Type::Float, Type::Duration, Type::Str, Type::Bytes, Type::Digest, Type::FsTree, Type::Regex, Type::Path,
            Type::ErasedRecord, Type::DynamicModule, Type::Status, Type::EnvPathList, Type::Error,
            Type::ProcessError, Type::Command, Type::Unit] {
            let id = table.intern(ty.clone());
            let flags = table.flags(id);
            assert_eq!(table.get(id), &ty);
            assert_eq!(flags.inference, ty.contains_inference());
            assert_eq!(table.intern(ty), id);
        }
        let first = Span::new(SourceId::new(0), 1, 2);
        let second = Span::new(SourceId::new(0), 3, 4);
        let mut facts = ExpressionTypes::default();
        let shared = Type::List(Box::new(Type::Str));
        facts.insert(second, shared.clone());
        facts.insert(first, shared.clone());
        assert_eq!(facts.into_map(), std::collections::BTreeMap::from([(first, shared.clone()), (second, shared)]));
    }

    #[test]
    fn finalization_visits_only_unfinished_facts_in_span_order() {
        use super::super::Type;
        let mut constraints = crate::sema::constraints::TypeConstraints::default();
        let span = |start| Span::new(SourceId::new(0), start, start + 1);
        let variable = constraints.fresh(span(100));
        let slotted = [span(6), span(2), span(4)];
        let slots = SlotRows {
            spans: slotted.to_vec(),
            by_span: slotted.iter().copied().enumerate().map(|(index, span)| (span, index as u32)).collect(),
            by_expr: Vec::new(),
        };
        let mut facts = ExpressionTypes::default();
        facts.attach(std::sync::Arc::new(FactSlots { local: slots, prefix: None }));
        facts.insert(span(6), Type::List(Box::new(variable.clone())));
        facts.insert(span(2), Type::Int);
        facts.insert(span(4), variable.clone());
        facts.insert(span(5), Type::Optional(Box::new(variable)));
        facts.insert(span(1), Type::Str);
        let mut visited = Vec::new();
        facts.for_each_sorted_inference_mut(|span, ty| {
            visited.push(*span);
            *ty = Type::Bool;
        });
        assert_eq!(visited, [span(4), span(5), span(6)]);
        assert_eq!(facts.get(&span(1)), Some(&Type::Str));
        assert_eq!(facts.get(&span(2)), Some(&Type::Int));
        for finished in [span(4), span(5), span(6)] { assert_eq!(facts.get(&finished), Some(&Type::Bool)); }
    }

    #[test]
    fn resumed_slots_match_a_fresh_index_for_shared_and_new_spans() {
        use crate::syntax::arena::{ArenaProgramBuilder, ArenaRange};
        let span = Span::new(SourceId::new(8), 0, 1);
        let mut base = ArenaProgramBuilder::with_token_capacity(4);
        let first = base.push_bool_expr(true, span);
        let base = base.finish_with_statements(ArenaRange::default());
        let prefix = std::sync::Arc::new(SlotRows::for_program(&base));
        let mut next = ArenaProgramBuilder::resume(base);
        let second = next.push_bool_expr(false, span);
        let third = next.push_null_expr(Span::new(SourceId::new(9), 0, 1));
        let program = next.finish_with_statements(ArenaRange::default());
        let reused = FactSlots::extending(&program, prefix);
        let fresh = FactSlots::new(&program);
        assert_eq!(reused.for_expr(first), reused.for_expr(second));
        assert_ne!(reused.for_expr(second), reused.for_expr(third));
        for expression in [first, second, third] {
            let span = program.arena.expr_span(expression);
            let slot = fresh.for_expr(expression);
            assert_eq!(reused.for_expr(expression), slot);
            assert_eq!(reused.for_span(&span), Some(slot));
            assert_eq!(*reused.span(slot), span);
        }
    }

    #[test]
    fn packed_span_keys_order_like_spans() {
        let max = u32::MAX as usize;
        let spans = [
            Span::new(SourceId::new(0), 0, 0), Span::new(SourceId::new(0), 0, max), Span::new(SourceId::new(0), 1, 1),
            Span::new(SourceId::new(0), max, max), Span::new(SourceId::new(1), 0, 0), Span::new(SourceId::new(1), 5, 9),
            Span::new(SourceId::new(1), 5, 7), Span::new(SourceId::new(max), max - 1, max), Span::new(SourceId::new(max), max, max),
        ];
        for left in spans {
            for right in spans {
                assert_eq!(span_order_key(left).cmp(&span_order_key(right)), left.cmp(&right), "{left:?} {right:?}");
            }
        }
    }

    #[test]
    fn fact_storage_preserves_out_of_order_slots() {
        let spans = [Span::new(SourceId::new(0), 1, 2), Span::new(SourceId::new(0), 3, 4), Span::new(SourceId::new(0), 5, 6)];
        let slots = SlotRows {
            spans: spans.to_vec(),
            by_span: spans.iter().copied().enumerate().map(|(index, span)| (span, index as u32)).collect(),
            by_expr: Vec::new(),
        };
        let mut facts = ExpressionTypes::default();
        facts.attach(std::sync::Arc::new(FactSlots { local: slots, prefix: None }));
        facts.insert(spans[2], super::super::Type::Int);
        assert_eq!(facts.values.len(), 1);
        facts.insert(spans[0], super::super::Type::Bool);
        assert_eq!(facts.get(&spans[2]), Some(&super::super::Type::Int));
        assert_eq!(facts.iter().map(|(span, _)| *span).collect::<Vec<_>>(), [spans[0], spans[2]]);
        facts.remove(&spans[0]);
        facts.insert(spans[0], super::super::Type::Bool);
        assert_eq!(facts.into_map().len(), 2);
    }

    #[test]
    fn pattern_fact_slots_share_written_types() {
        let parsed = Parser::parse_source_arena_only(SourceId::new(0), "pure value(x: Int?) -> Bool { x is Int }\n");
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let program = parsed.arena;
        let condition = (0..program.arena.expr_tags.len()).map(ExprId::from_index)
            .find(|&id| matches!(program.arena.expr_kind(id), ArenaExprKind::PatternTest { .. })).unwrap();
        let ArenaExprKind::PatternTest { arms, .. } = program.arena.expr_kind(condition) else { unreachable!() };
        let arms = program.arena.match_expr_arms(arms);
        let slots = std::sync::Arc::new(FactSlots::new(&program));
        let mut facts = ExpressionTypes::default();
        facts.attach(std::sync::Arc::clone(&slots));
        facts.insert(program.arena.expr_span(condition), super::super::Type::Bool);
        let mut propagating = ExpressionSpans::default();
        propagating.attach(slots);
        assert!(propagating.insert(program.arena.expr_span(condition)));
        for arm in arms {
            assert_eq!(facts.get_expr(&program, arm.value), Some(&super::super::Type::Bool));
            assert!(propagating.contains_expr(arm.value, &program.arena.expr_span(arm.value)));
        }
        assert_eq!(propagating.into_set().len(), 1);
        facts.remove(&program.arena.expr_span(condition));
        facts.insert_expr(&program, condition, super::super::Type::Bool);
        assert_eq!(facts.into_map().len(), 1);
    }
}
