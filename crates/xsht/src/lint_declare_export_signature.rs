use super::{ArenaStmtKind, Diagnostic, DiagnosticCode, FixHint, Label, Linter, Severity, Span, StmtId};
use xsh::frontend::syntax::lexer::Lexer;
use xsh::frontend::syntax::token::TokenTag;

pub(super) fn lint(linter: &mut Linter<'_>, statement: StmtId, exported: bool) {
    if !exported { return; }
    let stmt = linter.arena.stmt(statement);
    let (id, pure) = match stmt.kind {
        ArenaStmtKind::PureDef(id) => (id, true),
        ArenaStmtKind::ProcDef(id) | ArenaStmtKind::StreamDef(id) => (id, false),
        _ => return,
    };
    let def = linter.arena.function_def(id);
    let body = linter.arena.span(linter.arena.block(def.body).span);
    let Some(checked) = linter.checked_output.as_deref() else { return };
    let Some(declaration) = checked.checked_declarations.functions.get(&id) else { return };
    if declaration.body != body { return; }
    let Some(contract) = declaration.callable_contract() else { return };
    if contract.is_generic() { return; }
    let Some(signature) = &declaration.signature else { return };
    let params = linter.arena.params(def.params);
    if params.len() != signature.params.len() { return; }
    let mut edits = Vec::new();
    for (param, inferred) in params.iter().zip(&signature.params) {
        if param.annotation.is_some() || param.default.is_some() { continue; }
        let Some(ty) = inferred.ty.annotation_source() else { return };
        let span = linter.arena.span(param.span);
        let Some(text) = linter.source.get(span.range()) else { return };
        let name = param.name.as_str();
        let Some(offset) = text.find(&*name) else { return };
        edits.push((span.start() + offset + name.len(), format!(": {ty}")));
    }
    let Some(prefix) = linter.source.get(stmt.span.start()..body.start()) else { return };
    let tokens = Lexer::new(stmt.span.source_id, prefix).lex_compact().token_table;
    let mut depth = 0usize;
    let mut close = None;
    for index in 0..tokens.len() {
        match tokens.tag_at(index) {
            Some(TokenTag::LParen) => depth += 1,
            Some(TokenTag::RParen) if depth > 0 => {
                depth -= 1;
                if depth == 0 {
                    close = tokens.end_at(index, prefix).map(|end| stmt.span.start() + end);
                    break;
                }
            }
            _ => {}
        }
    }
    let Some(close) = close else { return };
    let mut suffix = String::new();
    if !pure && def.effects.is_none() {
        let Some(fact) = linter.checked_effect_fact(body) else { return };
        let Ok(Some(effects)) = fact.effective.concrete() else { return };
        let effects: rustc_hash::FxHashSet<_> = effects.into_iter().collect();
        suffix.push_str(&format!(" [{}]", super::effects_annotation(&effects)));
    }
    let return_ty = if def.return_ty_defaulted {
        let ty = match (&signature.return_ty, pure) {
            (super::Type::Result(ok, error), false) => {
                let (Some(ok), Some(error)) = (ok.annotation_source(), error.annotation_source()) else {
                    return;
                };
                format!("Result[{ok}, {error}]")
            }
            (ty, _) => {
                let Some(ty) = ty.annotation_source() else { return };
                ty
            }
        };
        Some(ty)
    } else {
        None
    };
    if let Some(ty) = return_ty {
        if def.effects.is_some() {
            let Some(clause) = super::scan_effect_list_span(linter.arena, def, stmt.span, linter.source) else { return };
            edits.push((clause.end(), format!(" -> {ty}")));
        } else {
            suffix.push_str(&format!(" -> {ty}"));
        }
    }
    if !suffix.is_empty() { edits.push((close, suffix)); }
    if edits.is_empty() { return; }
    edits.sort_by_key(|(offset, _)| *offset);
    let mut rewritten = linter.source.to_owned();
    for (offset, text) in edits.iter().rev() { rewritten.insert_str(*offset, text); }
    let mut inserted = Vec::with_capacity(edits.len());
    let mut shift = 0;
    for (offset, text) in &edits {
        inserted.push((offset + shift, text.len()));
        shift += text.len();
    }
    let source_id = stmt.span.source_id;
    let Some(annotated) = linter.inferred_proc_return_proof_facts(&rewritten, source_id, &[]) else { return };
    let Some(original) = linter.inferred_proc_return_proof_facts(linter.source, source_id, &inserted) else { return };
    if !original.preserved_by(&annotated) { return; }
    let message = format!("exported function `{}` has an inferred signature", def.name);
    let mut diagnostic = Diagnostic::new(Severity::Warning, message)
        .with_code(DiagnosticCode::LintDeclareExportSignature)
        .with_label(Label::secondary(stmt.span, "declare the inferred signature"));
    for (offset, text) in edits {
        let at = Span::at(stmt.span.source_id, offset);
        diagnostic = diagnostic.with_fix_hint(FixHint::replacement(at, "declare the inferred signature", text));
    }
    linter.diagnostics.push(diagnostic);
}
