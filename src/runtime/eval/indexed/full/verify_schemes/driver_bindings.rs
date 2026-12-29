use super::super::{decode, driver_owner_index, FullCursor, FullPayload, DRIVER_SLOT_DEFINITION, DRIVER_SLOT_TEMPORARY};
use super::{schema, FullDecoder, FullTag, IrVerifyError, Type, TypeId, ValueConversion};
use crate::symbol::Name;
use std::collections::{BTreeMap, BTreeSet};

/// The types an arm's pattern gives each slot it binds, one per binding
/// alternative; `None` when the subject's type is unknown.
type ArmBindings = BTreeMap<usize, Vec<Option<Type>>>;

/// What a driver step's own slots hold: the declared type of each slot, and
/// for each instruction directly under a pattern arm the bindings of that arm.
struct DriverBindings {
    declared: BTreeMap<usize, (TypeId, bool)>,
    arms: Vec<ArmBindings>,
    arm_of: BTreeMap<usize, usize>,
    /// Slots written only by patterns, so readable only inside their arms. A
    /// match arm that binds its whole subject also evaluates an operand early
    /// for the reads after the match, so its slot is not one of these.
    pattern_only: BTreeSet<usize>,
}

fn some_member(ty: &Type, admits: &impl Fn(&Type) -> bool) -> bool {
    match ty.unvalidated() {
        Type::Any | Type::Unknown => true,
        Type::Optional(inner) => some_member(inner, admits),
        Type::Union(members) => members.iter().any(|member| some_member(member, admits)),
        _ => admits(ty),
    }
}

fn has_field(ty: &Type, name: Name) -> bool {
    some_member(ty, &|ty| match ty.unvalidated() {
        Type::Record(_) | Type::ErasedRecord | Type::Module(_) | Type::DynamicModule => true,
        ty => matches!(crate::sema::check::Checker::fixed_field_type(ty, name), Some(Some(_))),
    })
}

fn displays(ty: &Type) -> bool {
    some_member(ty, &|ty| matches!(ty, Type::Tag(_)) || ValueConversion::Display.accepts(ty))
}

impl FullDecoder<'_> {
    /// Proves the slots that the patterns of a driver step bind: each arm
    /// gives its slots a type related to the declared one, a slot only patterns
    /// write is read inside an arm that binds it, and a field read, an
    /// interpolation or a print admits the type of the slot it reads.
    pub(in super::super) fn verify_driver_pattern_bindings(&self) -> Result<(), IrVerifyError> {
        let Some(owner) = driver_owner_index(self.owner) else { return Ok(()) };
        let slots = self.store.driver_steps[owner].slots.bounds(self.store.driver_slots.len())
            .ok_or_else(|| IrVerifyError::new("driver slot range is invalid"))?;
        let mut bindings = DriverBindings {
            declared: self.store.driver_slots[slots].iter()
                .filter(|slot| slot.flags & DRIVER_SLOT_DEFINITION == 0)
                .map(|slot| (slot.slot as usize, (slot.type_id, slot.flags & DRIVER_SLOT_TEMPORARY != 0)))
                .collect(),
            arms: Vec::new(),
            arm_of: BTreeMap::new(),
            pattern_only: BTreeSet::new(),
        };
        let mut constructs = Vec::new();
        for instruction in self.instruction_range.clone() {
            if matches!(self.store.tags[instruction], FullTag::StmtMatch | FullTag::ExprMatch | FullTag::StmtPatternIf | FullTag::ExprPatternIf | FullTag::StmtPatternWhile) {
                constructs.push((self.instruction_ancestors(instruction)?, instruction));
            }
        }
        // A subject is read under the arms around it, so outer constructs go first.
        constructs.sort_unstable();
        let mut matches = BTreeMap::new();
        for (_, instruction) in constructs {
            self.bind_driver_construct(instruction, &mut bindings, &mut matches)?;
        }
        let captured = bindings.arms.iter().flat_map(|arm| arm.keys().copied()).collect::<BTreeSet<_>>();
        if !captured.is_empty() {
            let writers = self.temporary_slot_writers(&captured)?;
            bindings.pattern_only = captured.into_iter().filter(|slot| {
                writers.get(slot).is_none_or(|writes| writes.initializers.is_empty() && writes.other == writes.pattern_matches.len() + writes.condition_declarations)
                    && bindings.declared.get(slot).is_none_or(|&(_, temporary)| temporary)
            }).collect();
        }
        for instruction in self.instruction_range.clone() {
            self.verify_driver_slot_consumer(instruction, &bindings)?;
        }
        Ok(())
    }

    fn instruction_ancestors(&self, mut instruction: usize) -> Result<usize, IrVerifyError> {
        let mut count = 0;
        while let Some(parent) = self.instruction_parent_of(instruction)? {
            count += 1;
            instruction = parent;
        }
        Ok(count)
    }

    fn bind_driver_construct(
        &self, instruction: usize, bindings: &mut DriverBindings, matches: &mut BTreeMap<usize, ArmBindings>,
    ) -> Result<(), IrVerifyError> {
        match self.store.tags[instruction] {
            FullTag::StmtMatch => {
                let schema::StmtView::Match { value, arms, .. } = self.statement_view(instruction)? else { unreachable!() };
                let mut subject = self.driver_value_type(value.raw() as usize, bindings)?;
                for arm in arms {
                    let (pattern, guard, body) = arm?;
                    let mut children = guard.map(|guard| guard.raw() as usize).into_iter().collect::<Vec<_>>();
                    for statement in body { children.push(statement?.raw() as usize); }
                    let arm = self.driver_arm_bindings(pattern.raw(), subject.as_ref(), bindings)?;
                    bindings.enter(arm, children);
                    subject = self.subject_after_arm(pattern.raw(), guard.is_some(), subject)?;
                }
            }
            FullTag::ExprMatch => { self.bind_driver_match(instruction, bindings, matches)?; }
            FullTag::StmtPatternIf => {
                let schema::StmtView::PatternIf { branches, .. } = self.statement_view(instruction)? else { unreachable!() };
                for branch in branches {
                    let (condition, body, _) = branch?;
                    let arm = self.bind_driver_match(condition.raw() as usize, bindings, matches)?;
                    bindings.enter(arm, body.map(|statement| statement.map(|statement| statement.raw() as usize)).collect::<Result<_, _>>()?);
                }
            }
            FullTag::ExprPatternIf => {
                let schema::ExprView::PatternIf { branches, .. } = self.expression_view(instruction)? else { unreachable!() };
                for branch in branches {
                    let (condition, value, _) = branch?;
                    let arm = self.bind_driver_match(condition.raw() as usize, bindings, matches)?;
                    bindings.enter(arm, vec![value.raw() as usize]);
                }
            }
            FullTag::StmtPatternWhile => {
                let schema::StmtView::PatternWhile { condition, body, .. } = self.statement_view(instruction)? else { unreachable!() };
                let arm = self.bind_driver_match(condition.raw() as usize, bindings, matches)?;
                bindings.enter(arm, body.map(|statement| statement.map(|statement| statement.raw() as usize)).collect::<Result<_, _>>()?);
            }
            _ => unreachable!("only pattern constructs are collected"),
        }
        Ok(())
    }

    /// Enters the arms of a `MatchExpr` once and returns every binding they
    /// make, which is what a pattern condition gives its body.
    fn bind_driver_match(
        &self, instruction: usize, bindings: &mut DriverBindings, matches: &mut BTreeMap<usize, ArmBindings>,
    ) -> Result<ArmBindings, IrVerifyError> {
        if let Some(bound) = matches.get(&instruction) { return Ok(bound.clone()); }
        let mut bound = ArmBindings::new();
        if self.store.tags[instruction] == FullTag::ExprMatch {
            let schema::ExprView::MatchExpr { value, arms, .. } = self.expression_view(instruction)? else { unreachable!() };
            let mut subject = self.driver_value_type(value.raw() as usize, bindings)?;
            for arm in arms {
                let (pattern, guard, value) = arm?;
                let arm = self.driver_arm_bindings(pattern.raw(), subject.as_ref(), bindings)?;
                for (&slot, types) in &arm { bound.entry(slot).or_default().extend(types.iter().cloned()); }
                bindings.enter(arm, guard.map(|guard| guard.raw() as usize).into_iter().chain([value.raw() as usize]).collect());
                subject = self.subject_after_arm(pattern.raw(), guard.is_some(), subject)?;
            }
        }
        matches.insert(instruction, bound.clone());
        Ok(bound)
    }

    fn driver_arm_bindings(&self, pattern: u32, subject: Option<&Type>, bindings: &DriverBindings) -> Result<ArmBindings, IrVerifyError> {
        let mut bound = ArmBindings::new();
        self.visit_pattern_writer_types(pattern, subject, (), |_, _| (), |slot, ty, _| {
            if let Some(ty) = ty && let Some(&(declared, _)) = bindings.declared.get(&slot) {
                let declared = self.semantic_type(declared)?;
                if !self.checked_type_fits(ty, &declared) && !self.checked_type_fits(&declared, ty) {
                    return Err(IrVerifyError::new("driver pattern binding disagrees with the type of its slot"));
                }
            }
            bound.entry(slot).or_default().push(ty.cloned());
            Ok(())
        }, |_| Ok(()))?;
        Ok(bound)
    }

    /// The type a pattern subject is known to have. A subject whose type does
    /// not derive gives its bindings no type.
    fn driver_value_type(&self, value: usize, bindings: &DriverBindings) -> Result<Option<Type>, IrVerifyError> {
        if let Some(slot) = self.driver_slot_read(value)? {
            if let Some(&(declared, _)) = bindings.declared.get(&slot) { return self.semantic_type(declared).map(Some); }
            if let Some(types) = self.enclosing_arm_types(value, slot, bindings)? {
                return Ok(match types { [ty] => ty.clone(), _ => None });
            }
        }
        Ok(self.derive_checked_expression_type(value).ok().flatten())
    }

    fn driver_slot_read(&self, value: usize) -> Result<Option<usize>, IrVerifyError> {
        if self.store.tags.get(value) != Some(&FullTag::ExprParam) { return Ok(None); }
        let schema::ExprView::Param(slot) = self.expression_view(value)? else { unreachable!() };
        Ok(Some(slot))
    }

    /// The types of `slot` in the nearest arm around `instruction` that binds it.
    fn enclosing_arm_types<'b>(&self, mut instruction: usize, slot: usize, bindings: &'b DriverBindings) -> Result<Option<&'b [Option<Type>]>, IrVerifyError> {
        loop {
            if let Some(types) = bindings.arm_of.get(&instruction).and_then(|&arm| bindings.arms[arm].get(&slot)) {
                return Ok(Some(types));
            }
            let Some(parent) = self.instruction_parent_of(instruction)? else { return Ok(None) };
            instruction = parent;
        }
    }

    fn verify_driver_slot_consumer(&self, instruction: usize, bindings: &DriverBindings) -> Result<(), IrVerifyError> {
        match self.store.tags[instruction] {
            FullTag::ExprParam => {
                if let Some(slot) = self.driver_slot_read(instruction)?
                    && bindings.pattern_only.contains(&slot)
                    && self.enclosing_arm_types(instruction, slot, bindings)?.is_none()
                {
                    return Err(IrVerifyError::new("driver pattern binding is read outside the arms that bind it"));
                }
            }
            FullTag::ExprField => {
                let schema::ExprView::Field { base, name, .. } = self.expression_view(instruction)? else { unreachable!() };
                if let Some(slot) = self.driver_slot_read(base.raw() as usize)? {
                    self.verify_driver_slot_admits(base.raw() as usize, slot, bindings, "driver field read is absent from its slot type", |ty| has_field(ty, name))?;
                }
            }
            FullTag::IntFieldSlot => {
                let payload = FullPayload { store: self.store, cursor: FullCursor::new(self.store.payload(self.store.data[instruction].range())?) };
                let schema::IntView::FieldSlot { slot, field, .. } = schema::IntView::decode_from_decoder(self, FullTag::IntFieldSlot, payload)? else { unreachable!() };
                self.verify_driver_slot_admits(instruction, slot, bindings, "driver field read is absent from its slot type", |ty| has_field(ty, field))?;
            }
            FullTag::ExprFmtString | FullTag::ExprPathFmtString => {
                let (schema::ExprView::FmtString(parts) | schema::ExprView::PathFmtString { parts, .. }) = self.expression_view(instruction)? else { unreachable!() };
                for part in parts {
                    if let decode::FmtPartView::Expr(value, ..) = part? { self.verify_driver_display(value.raw() as usize, bindings)?; }
                }
            }
            FullTag::StmtPrint => {
                let schema::StmtView::Print { args, .. } = self.statement_view(instruction)? else { unreachable!() };
                for value in args { self.verify_driver_display(value?.raw() as usize, bindings)?; }
            }
            _ => {}
        }
        Ok(())
    }

    fn verify_driver_display(&self, value: usize, bindings: &DriverBindings) -> Result<(), IrVerifyError> {
        let Some(slot) = self.driver_slot_read(value)? else { return Ok(()) };
        self.verify_driver_slot_admits(value, slot, bindings, "driver interpolation or print reads a slot whose type has no text", displays)
    }

    fn verify_driver_slot_admits(
        &self, read: usize, slot: usize, bindings: &DriverBindings, message: &str, admits: impl Fn(&Type) -> bool,
    ) -> Result<(), IrVerifyError> {
        let bound = self.enclosing_arm_types(read, slot, bindings)?;
        if bound.is_none() && bindings.pattern_only.contains(&slot) {
            return Err(IrVerifyError::new("driver pattern binding is read outside the arms that bind it"));
        }
        let declared = bindings.declared.get(&slot).map(|&(declared, _)| self.semantic_type(declared)).transpose()?;
        let derived = if bound.is_none() && declared.is_none() && self.store.tags[read] == FullTag::ExprParam {
            self.derive_checked_expression_type(read).ok().flatten()
        } else { None };
        if bound.unwrap_or_default().iter().flatten().chain(&declared).chain(&derived).all(admits) { Ok(()) } else { Err(IrVerifyError::new(message)) }
    }
}

impl DriverBindings {
    fn enter(&mut self, arm: ArmBindings, children: Vec<usize>) {
        if arm.is_empty() { return; }
        let index = self.arms.len();
        self.arms.push(arm);
        self.arm_of.extend(children.into_iter().map(|child| (child, index)));
    }
}
