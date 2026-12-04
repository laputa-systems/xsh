use super::decode::ListView;
use super::schema::{PatternView, StmtView};
use super::{
    Arc, BuildExprId, BuildPatternId, BuildStmtId, FullExecution, FullTag, FxHashMap,
    LoweredValue, Name, NameText,
};
use smallvec::SmallVec;
use std::sync::OnceLock;

type StatementMatchArms<'a> =
    ListView<'a, (BuildPatternId, Option<BuildExprId>, Vec<BuildStmtId>)>;

const MIN_INDEXED_VARIANTS: usize = 7;

#[derive(Debug, Default)]
pub(super) struct StatementMatchIndexes {
    instructions: FxHashMap<u32, OnceLock<Option<Arc<IndexedStatementMatch>>>>,
}

impl Clone for StatementMatchIndexes {
    fn clone(&self) -> Self {
        Self {
            instructions: self.instructions.keys()
                .map(|&id| (id, OnceLock::new()))
                .collect(),
        }
    }
}

impl StatementMatchIndexes {
    pub(super) fn from_tags(tags: &[FullTag]) -> Self {
        Self {
            instructions: tags.iter().enumerate()
                .filter(|(_, tag)| **tag == FullTag::StmtMatch)
                .map(|(id, _)| {
                    let instruction = u32::try_from(id).expect("builder instruction IDs fit u32");
                    (instruction, OnceLock::new())
                })
                .collect(),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(in crate::runtime::eval) struct StatementMatchArm {
    pub(in crate::runtime::eval) pattern: u32,
    pub(in crate::runtime::eval) guard: Option<u32>,
    pub(in crate::runtime::eval) body: u32,
}

#[derive(Debug)]
pub(in crate::runtime::eval) struct IndexedStatementMatch {
    family: Name,
    by_variant: FxHashMap<NameText, SmallVec<[StatementMatchArm; 1]>>,
    fallback: Option<StatementMatchArm>,
}

impl IndexedStatementMatch {
    fn prepare(execution: &FullExecution<'_>, arms: StatementMatchArms<'_>) -> Option<Self> {
        let last = arms.len().checked_sub(1)?;
        let mut family = None;
        let mut by_variant = FxHashMap::<_, SmallVec<[_; 1]>>::default();
        let mut fallback = None;
        for (ordinal, arm) in arms.enumerate() {
            let (pattern, guard, body) = arm.ok()?;
            let arm = StatementMatchArm {
                pattern: pattern.raw(),
                guard: guard.map(|guard| guard.raw()),
                body: body.block_id(),
            };
            let (tag, payload) = execution.pattern(pattern.raw()).ok()?;
            let (type_name, name) = match PatternView::decode(execution, tag, payload).ok()? {
                PatternView::Tag { type_name, name, .. } |
                PatternView::TagTest { type_name, name, .. } => (type_name, name),
                PatternView::Wildcard | PatternView::Bind { .. } if ordinal == last => {
                    fallback = Some(arm);
                    continue;
                }
                _ => return None,
            };
            if *family.get_or_insert(type_name) != type_name {
                return None;
            }
            by_variant.entry(name.as_str()).or_default().push(arm);
        }
        if by_variant.len() < MIN_INDEXED_VARIANTS {
            return None;
        }
        Some(Self { family: family?, by_variant, fallback })
    }

    fn candidates(&self, value: &LoweredValue) -> &[StatementMatchArm] {
        if let LoweredValue::Tag(tag) = value
            && tag.type_name == self.family
            && let Some(arms) = self.by_variant.get(tag.name.as_ref())
        {
            return arms;
        }
        &[]
    }

    pub(in crate::runtime::eval) fn arm_at(
        &self,
        subject: &LoweredValue,
        offset: usize,
    ) -> Option<StatementMatchArm> {
        let candidates = self.candidates(subject);
        if offset == candidates.len() {
            self.fallback
        } else {
            candidates.get(offset).copied()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::noncompletion_tests;
    use super::super::LoweredTagValue;
    use super::*;

    #[test]
    fn indexes_verified_statement_match_by_nominal_variant_in_source_order() {
        let program = noncompletion_tests::checked_program("enum-dispatch.xsh", r#"
enum Dispatch { A, B, C, D, E, F, Last(Int), Other }
proc visit(item: Dispatch, ready: Bool) -> Int {
  var selected = 0
  match item {
    Last(value) if ready => selected = value
    A => selected = 1
    B => selected = 2
    C => selected = 3
    D => selected = 4
    E => selected = 5
    F => selected = 6
    Last(value) => selected = value + 1
    else => selected = -1
  }
  return selected
}
"#);
        let function = noncompletion_tests::function_index(&program, "visit");
        let execution = program.function_view_at(function).unwrap().execution().unwrap();
        let instruction = execution.instruction_range.clone()
            .find(|&instruction| program.store.tags[instruction] == FullTag::StmtMatch)
            .expect("fixture lowers to a generic statement match") as u32;
        let (tag, payload) = execution.instruction_id(instruction).unwrap();
        let StmtView::Match { arms, .. } = StmtView::decode(&execution, tag, payload).unwrap() else {
            panic!("fixture has a generic match view");
        };
        let plan = execution.indexed_statement_match(instruction, arms.len())
            .expect("wide constructor match is indexed");
        let mut rows = arms.map(|row| row.unwrap().2.block_id());
        let first = rows.next().unwrap();
        let second = rows.nth(6).unwrap();
        let fallback = rows.next().unwrap();

        let value = |type_name| LoweredValue::Tag(Box::new(LoweredTagValue {
            type_name,
            name: Arc::from("Last"),
            fields: vec![LoweredValue::Int(1)],
            wire: None,
        }));
        let matching = value(plan.family);
        assert_eq!(plan.arm_at(&matching, 0).unwrap().body, first);
        assert_eq!(plan.arm_at(&matching, 1).unwrap().body, second);
        assert_eq!(plan.arm_at(&matching, 2).unwrap().body, fallback);
        assert!(plan.arm_at(&matching, 3).is_none());

        let foreign = value(program.symbols.intern("Foreign"));
        assert_eq!(plan.arm_at(&foreign, 0).unwrap().body, fallback);
        assert!(plan.arm_at(&foreign, 1).is_none());
        assert_eq!(plan.arm_at(&LoweredValue::Unit, 0).unwrap().body, fallback);
    }
}

impl FullExecution<'_> {
    pub(in crate::runtime::eval) fn indexed_statement_match(
        &self,
        instruction: u32,
        arm_count: usize,
    ) -> Option<Arc<IndexedStatementMatch>> {
        if !self.verified
            || arm_count < MIN_INDEXED_VARIANTS
            || !self.instruction_range.contains(&(instruction as usize))
        {
            return None;
        }
        let index = self.program().statement_match_indexes.instructions.get(&instruction)?;
        index
            .get_or_init(|| {
                let (tag, payload) = self.instruction_id(instruction).ok()?;
                let StmtView::Match { arms, .. } = StmtView::decode(self, tag, payload).ok()? else {
                    return None;
                };
                IndexedStatementMatch::prepare(self, arms).map(Arc::new)
            })
            .clone()
    }
}
