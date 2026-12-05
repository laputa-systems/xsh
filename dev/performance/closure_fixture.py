"""Generate the short-command closure fixture and compute its expected output independently.

The closure has eight leaves, sixteen intermediates importing two leaves each
and sixteen commands importing two intermediates each, all beside one static
entry and one dynamic entry that loads 64 plugins with module.load. Every
constant comes from a seeded generator, so the oracle evaluates the same
arithmetic in Python from the specification and never reads XSH output.
"""

from __future__ import annotations

from dataclasses import dataclass
import enum
import json
from pathlib import Path
import random

MODULUS = 1_000_003
LEAVES = 8
INTERMEDIATES = 16
COMMANDS = 16
PLUGINS = 64
STATIC_ENTRY = 'main.xsh'
DYNAMIC_ENTRY = 'catalog.xsh'


class Edit(enum.Enum):
    NONE = 'none'
    VALUE = 'value'
    COMMENT = 'comment'


@dataclass(frozen=True)
class Step:
    multiplier: int
    offset: int


@dataclass(frozen=True)
class Module:
    name: str
    imports: tuple[str, ...]
    salt: int
    steps: tuple[Step, ...]


@dataclass(frozen=True)
class Spec:
    seed: int = 47
    helpers: int = 24
    plugin_helpers: int = 4
    command: int = 5
    argument: int = 12345

    def __post_init__(self):
        if self.helpers < 1 or self.plugin_helpers < 1:
            raise ValueError('every module needs at least one helper')
        if not 0 <= self.command < COMMANDS or not 0 <= self.argument < MODULUS:
            raise ValueError('command or argument out of range')

    @property
    def command_name(self) -> str:
        return f'cmd_{self.command:02d}'


@dataclass(frozen=True)
class Closure:
    leaves: tuple[Module, ...]
    intermediates: tuple[Module, ...]
    commands: tuple[Module, ...]
    plugins: tuple[Module, ...]

    def module(self, name: str) -> Module:
        for module in (*self.leaves, *self.intermediates, *self.commands, *self.plugins):
            if module.name == name:
                return module
        raise KeyError(name)


def closure(spec: Spec) -> Closure:
    rng = random.Random(spec.seed)

    def steps(count):
        return tuple(Step(rng.randrange(3, 997), rng.randrange(1, 9973)) for _ in range(count))

    def module(name, imports, count):
        return Module(name, imports, rng.randrange(1, 997), steps(count))

    leaves = tuple(module(f'leaf_{index}', (), spec.helpers) for index in range(LEAVES))
    intermediates = tuple(module(f'mid_{index:02d}', (f'leaf_{index % LEAVES}', f'leaf_{(index + 1 + index // LEAVES) % LEAVES}'),
                                 spec.helpers) for index in range(INTERMEDIATES))
    commands = tuple(module(f'cmd_{index:02d}', (f'mid_{index:02d}', f'mid_{(index * 5 + 3) % INTERMEDIATES:02d}'),
                            spec.helpers) for index in range(COMMANDS))
    plugins = tuple(module(f'plugin_{index:02d}', (f'cmd_{index % COMMANDS:02d}',), spec.plugin_helpers)
                    for index in range(PLUGINS))
    for row in (*intermediates, *commands):
        if row.imports[0] == row.imports[1]:
            raise ValueError(f'{row.name} imports one module twice')
    return Closure(leaves, intermediates, commands, plugins)


def edited_leaf(spec: Spec) -> str:
    graph = closure(spec)
    return graph.module(graph.module(spec.command_name).imports[0]).imports[0]


def _step_source(index: int, step: Step) -> str:
    return (f'pure step_{index}(x: Int) -> Int {{\n'
            f'  let folded = (x * {step.multiplier} + {step.offset}) % {MODULUS}\n'
            f'  let parts = [folded % 97, folded / 97 % 89, {index}]\n'
            f'  let total = parts |> sum()\n'
            f'  if folded % 2 == 0 {{ folded / 2 + total }} else {{ folded + total }}\n'
            f'}}\n')


def _chain_source(steps: tuple[Step, ...]) -> str:
    lines = ['pure chain(x: Int) -> Int {', '  let v0 = step_0(x)']
    lines += [f'  let v{index} = step_{index}(v{index - 1})' for index in range(1, len(steps))]
    lines += [f'  v{len(steps) - 1}', '}']
    return '\n'.join(lines) + '\n'


def _body(module: Module) -> str:
    return '\n'.join(_step_source(index, step) for index, step in enumerate(module.steps)) + '\n' + _chain_source(module.steps)


def _leaf_source(module: Module, revision: int, salt: int) -> str:
    return (f'##! Generated leaf {module.name}.\n\n'
            f'## Revision of this leaf.\nexport const REVISION = {revision}\n'
            f'const SALT = {salt}\n\n'
            '## One reading taken by a leaf.\nexport type Reading = {source: Str, value: Int}\n\n'
            f'{_body(module)}\n'
            '## Read a value through this leaf.\n'
            f'export pure reading(x: Int) -> Reading {{\n'
            f'  Reading(source: "{module.name}", value: chain(x + SALT))\n'
            '}\n')


def _intermediate_source(module: Module) -> str:
    left, right = module.imports
    return (f'##! Generated intermediate {module.name}.\n\nuse {left}\nuse {right}\n\n'
            f'## Revision of this intermediate.\nexport const REVISION = {left}.REVISION + {right}.REVISION\n'
            f'const SALT = {module.salt}\n\n'
            f'type Pair = {{left: {left}.Reading, right: {right}.Reading}}\n\n'
            f'{_body(module)}\n'
            '## Combine two leaf readings.\n'
            'export pure combine(x: Int) -> Int {\n'
            f'  let pair = Pair(left: {left}.reading(x), right: {right}.reading(x + 1))\n'
            '  chain((pair.left.value * 7 + pair.right.value + SALT) % ' f'{MODULUS})\n'
            '}\n')


def _command_source(module: Module) -> str:
    left, right = module.imports
    return (f'##! Generated command {module.name}.\n\nuse {left}\nuse {right}\n\n'
            f'## Revision of this command.\nexport const REVISION = {left}.REVISION + {right}.REVISION\n'
            f'## Name of this command.\nexport const NAME = "{module.name}"\n'
            f'const SALT = {module.salt}\n\n'
            f'{_body(module)}\n'
            '## Run this command.\n'
            'export pure execute(x: Int) -> Int {\n'
            f'  chain(({left}.combine(x) + {right}.combine(x + 2) + SALT) % {MODULUS})\n'
            '}\n')


def _plugin_source(module: Module) -> str:
    command, = module.imports
    return (f'##! Generated plugin {module.name}.\n\nuse {command}\n\n'
            f'const SALT = {module.salt}\n\n'
            f'{_body(module)}\n'
            f'## Name of this plugin.\nexport pure name() -> Str {{ "{module.name}" }}\n\n'
            f'## Revision of this plugin.\nexport pure revision() -> Int {{ {command}.REVISION }}\n\n'
            '## Value of this plugin.\n'
            f'export pure value(x: Int) -> Int {{ chain(({command}.execute(x) + SALT) % {MODULUS}) }}\n')


def _static_entry(graph: Closure) -> str:
    uses = ''.join(f'use {module.name}\n' for module in graph.commands)
    branches = ' else '.join(f'if name == {module.name}.NAME {{\n'
                             f'  Outcome(command: name, input: input, result: {module.name}.execute(input), '
                             f'revision: {module.name}.REVISION)\n}}' for module in graph.commands)
    return (f'{uses}\n'
            'type Outcome = {command: Str, input: Int, result: Int, revision: Int}\n\n'
            'let name = args[0]\n'
            'let input = args[1] as Int\n'
            f'let outcome = {branches} else {{\n  Outcome(command: name, input: input, result: -1, revision: -1)\n}}\n'
            'print (json.encode(outcome)?)\n'
            'exit 4 unless outcome.revision > 0\n')


def _dynamic_entry(graph: Closure) -> str:
    uses = ''.join(f'use {module.name}\n' for module in graph.commands)
    revision = ' + '.join(f'{module.name}.REVISION' for module in graph.commands)
    return (f'{uses}\n'
            'type Plugin = module {\n'
            '  export pure name() -> Str\n'
            '  export pure revision() -> Int\n'
            '  export pure value(x: Int) -> Int\n'
            '}\n'
            'type Row = {plugin: Str, result: Int, revision: Int}\n'
            'type Summary = {plugins: Int, static_revision: Int, total: Int}\n\n'
            'let input = args[0] as Int\n'
            'let here = process.script_path()?.parent()\n'
            'var total = 0\n'
            'var loaded = 0\n'
            f'for index in range({len(graph.plugins)}) {{\n'
            '  let suffix = if index < 10 { f"0{index}" } else { f"{index}" }\n'
            '  let plugin = module.load(fp"{here}/plugin_{suffix}.xsh")?.require(Plugin)?\n'
            '  let row = Row(plugin: plugin.name(), result: plugin.value(input), revision: plugin.revision())\n'
            '  print (json.encode(row)?)\n'
            f'  total = (total + row.result) % {MODULUS}\n'
            '  loaded += 1\n'
            '}\n'
            f'print (json.encode(Summary(plugins: loaded, static_revision: {revision}, total: total))?)\n')


def generate(root: Path, spec: Spec, edit: Edit = Edit.NONE) -> None:
    graph = closure(spec)
    root.mkdir(parents=True, exist_ok=True)
    sources = {}
    for module in graph.leaves:
        sources[module.name] = _leaf_source(module, 1, module.salt)
    for module in graph.intermediates:
        sources[module.name] = _intermediate_source(module)
    for module in graph.commands:
        sources[module.name] = _command_source(module)
    for module in graph.plugins:
        sources[module.name] = _plugin_source(module)
    sources[STATIC_ENTRY.removesuffix('.xsh')] = _static_entry(graph)
    sources[DYNAMIC_ENTRY.removesuffix('.xsh')] = _dynamic_entry(graph)
    for name, text in sources.items():
        (root / f'{name}.xsh').write_text(text)
    apply_edit(root, spec, edit)


def apply_edit(root: Path, spec: Spec, edit: Edit) -> None:
    leaf = closure(spec).module(edited_leaf(spec))
    text = _leaf_source(leaf, 1, leaf.salt)
    if edit is Edit.VALUE:
        text = _leaf_source(leaf, 2, leaf.salt + 1)
    elif edit is Edit.COMMENT:
        text += '# An edit that changes no behavior.\n'
    (root / f'{leaf.name}.xsh').write_text(text)


def _chain(module: Module, x: int) -> int:
    for index, step in enumerate(module.steps):
        folded = (x * step.multiplier + step.offset) % MODULUS
        total = folded % 97 + folded // 97 % 89 + index
        x = folded // 2 + total if folded % 2 == 0 else folded + total
    return x


class _Evaluator:
    def __init__(self, spec: Spec, edit: Edit):
        self.graph = closure(spec)
        self.edited = edited_leaf(spec) if edit is Edit.VALUE else None

    def revision(self, name: str) -> int:
        module = self.graph.module(name)
        if not module.imports:
            return 2 if name == self.edited else 1
        return sum(self.revision(child) for child in module.imports)

    def leaf(self, name: str, x: int) -> int:
        module = self.graph.module(name)
        return _chain(module, x + module.salt + (name == self.edited))

    def intermediate(self, name: str, x: int) -> int:
        module = self.graph.module(name)
        left, right = module.imports
        return _chain(module, (self.leaf(left, x) * 7 + self.leaf(right, x + 1) + module.salt) % MODULUS)

    def command(self, name: str, x: int) -> int:
        module = self.graph.module(name)
        left, right = module.imports
        return _chain(module, (self.intermediate(left, x) + self.intermediate(right, x + 2) + module.salt) % MODULUS)

    def plugin(self, module: Module, x: int) -> int:
        return _chain(module, (self.command(module.imports[0], x) + module.salt) % MODULUS)


def _line(value: dict[str, object]) -> bytes:
    return json.dumps(value, sort_keys=True, separators=(',', ':')).encode() + b'\n'


def static_expected(spec: Spec, edit: Edit = Edit.NONE) -> bytes:
    evaluator = _Evaluator(spec, edit)
    name = spec.command_name
    return _line({'command': name, 'input': spec.argument, 'result': evaluator.command(name, spec.argument),
                  'revision': evaluator.revision(name)})


def dynamic_expected(spec: Spec, edit: Edit = Edit.NONE) -> bytes:
    evaluator = _Evaluator(spec, edit)
    rows = []
    total = 0
    for module in evaluator.graph.plugins:
        result = evaluator.plugin(module, spec.argument)
        total = (total + result) % MODULUS
        rows.append(_line({'plugin': module.name, 'result': result, 'revision': evaluator.revision(module.imports[0])}))
    static_revision = sum(evaluator.revision(module.name) for module in evaluator.graph.commands)
    rows.append(_line({'plugins': len(evaluator.graph.plugins), 'static_revision': static_revision, 'total': total}))
    return b''.join(rows)


def static_arguments(spec: Spec) -> tuple[str, ...]:
    return (spec.command_name, str(spec.argument))


def dynamic_arguments(spec: Spec) -> tuple[str, ...]:
    return (str(spec.argument),)
