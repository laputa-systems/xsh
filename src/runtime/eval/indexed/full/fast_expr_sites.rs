use super::decode::RecordEntryView;
use super::schema::{ExprView, StmtView};
use super::{FullExecution, FullTag};

const ANALYSIS_DEPTH: u8 = 6;

impl FullExecution<'_> {
    pub(in crate::runtime::eval) fn fast_expr_cannot_complete(&self, instruction: u32) -> bool {
        let marks = self.store().in_place.get().expect("verified full IR has an in-place mark table");
        if let Some(known) = marks.fast_expr_cannot_complete(instruction) {
            return known;
        }
        let cannot_complete = self.fast_expr_rejects_every_path(instruction, ANALYSIS_DEPTH);
        marks.learn_fast_expr_outcome(instruction, cannot_complete);
        cannot_complete
    }

    fn fast_expr_rejects_every_path(&self, instruction: u32, depth: u8) -> bool {
        if depth == 0 || self.is_in_place(instruction) {
            return false;
        }
        let Ok((tag, payload)) = self.instruction_id(instruction) else { return false };
        if !matches!(tag, FullTag::ExprValueBlock | FullTag::ExprIf | FullTag::ExprRecord) {
            return false;
        }
        match ExprView::decode(self, tag, payload) {
            Ok(ExprView::ValueBlock { mut body, .. }) => {
                if body.len() != 1 {
                    return true;
                }
                let stmt = match body.next() {
                    None => return true,
                    Some(Err(_)) => return false,
                    Some(Ok(stmt)) => stmt.raw(),
                };
                if self.transfers_resource(stmt) {
                    return true;
                }
                let Ok((stmt_tag, stmt_payload)) = self.instruction_id(stmt) else { return false };
                match StmtView::decode(self, stmt_tag, stmt_payload) {
                    Ok(StmtView::Value { value }) => self.fast_expr_rejects_every_path(value.raw(), depth - 1),
                    Ok(_) => true,
                    Err(_) => false,
                }
            }
            Ok(ExprView::IfExpr { branches, else_value, .. }) => {
                let mut earlier_condition_rejects = false;
                for branch in branches {
                    let Ok((condition, value)) = branch else { return false };
                    earlier_condition_rejects |= self.fast_expr_rejects_every_path(condition.raw(), depth - 1);
                    if !earlier_condition_rejects && !self.fast_expr_rejects_every_path(value.raw(), depth - 1) {
                        return false;
                    }
                }
                earlier_condition_rejects || self.fast_expr_rejects_every_path(else_value.raw(), depth - 1)
            }
            Ok(ExprView::Record(entries)) => {
                for entry in entries {
                    match entry {
                        Ok(RecordEntryView::Field(_, value)) => {
                            if self.fast_expr_rejects_every_path(value.raw(), depth - 1) {
                                return true;
                            }
                        }
                        Ok(_) => return true,
                        Err(_) => return false,
                    }
                }
                false
            }
            _ => false,
        }
    }
}
