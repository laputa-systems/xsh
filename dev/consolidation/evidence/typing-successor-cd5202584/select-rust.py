from pathlib import Path
import re
lane = Path('/home/josh/d/laputa-systems/xsh/.work/wt/typing-on-consolidation')
scratch = lane / '.work/tmp/typing-successor-final'
old = lane / 'dev/consolidation/evidence/typing-on-consolidation-ff5a21f81'
baseline = set((lane / 'dev/consolidation/winddown/evidence/typing-8475984a9/rust-selectors.txt').read_text().splitlines())
assert len(baseline) == 288
retained = set(baseline)
for p in [old / 'schema.stdout', * (old / 'rust').glob('*.stdout.log')]:
    retained.update(re.findall(r'^test (\S+) \.\.\. ok$', p.read_text(), re.M))
assert len(retained) == 319, len(retained)
all_tests = {line.removesuffix(': test') for line in (scratch / 'harness-list.txt').read_text().splitlines() if line.endswith(': test')}
assert not (retained - all_tests), sorted(retained - all_tests)
ignored = {'sema::check::resource::tests::w9_resource_scope_attribution'}
groups = {
 'retained': retained,
 'checker': {n for n in all_tests if n.startswith('sema::check::')} - ignored,
 'constraints': {n for n in all_tests if n.startswith('sema::constraints::tests::')},
 'schemes': {n for n in all_tests if n.startswith('sema::schemes::tests::')},
 'verifier': {n for n in all_tests if 'full_verifier_' in n},
 'runtime-generic': {n for n in all_tests if 'generic' in n and 'sema::' not in n},
}
extra = ['user_schemes_execute_after_frontend_drop_on_both_routes', 'builtin_templates_execute_checked_calls_after_frontend_drop_on_both_routes', 'symbolic_substitution_charges_cloned_type_and_row_evidence', 'substitutions_share_one_type_materialization_budget', 'runtime_captures_keep', 'full_indexed_layouts_keep_hot_rows_compact']
for s in extra:
    matches = {n for n in all_tests if s in n}
    assert matches, s
    groups[s] = matches
for name, count in [('checker',113),('constraints',49),('schemes',10),('verifier',28)]:
    assert len(groups[name]) == count, (name,len(groups[name]))
selected = set().union(*groups.values())
assert not (selected & ignored)
(scratch / 'combined-selectors.txt').write_text(''.join(n+'\n' for n in sorted(selected)))
(scratch / 'selection-summary.txt').write_text(''.join(f'{k}={len(v)}\n' for k,v in groups.items()) + f'distinct={len(selected)}\nexisting-ignored-resource-probe=1 (not selected)\nmissing=0\nmigrated=0\n')
print((scratch / 'selection-summary.txt').read_text())
