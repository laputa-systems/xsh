import Xsh.Syntax.Grammar.Basic

/-! # The XSH grammar

This module defines XSH's productions and binary-operator table. It is the
definition: the Rust copies that the implementation reads,
`src/syntax/grammar/productions.rs` and `src/syntax/grammar/operators.rs`, are
written from it by `formal/scripts/ExportGrammar.lean`, and a Cargo test
(`syntax::grammar::lean::`) fails when they differ from it. To change the
grammar, edit this file, then from the repository root:

```sh
lake --dir=.work --file=formal/lakefile.toml build Xsh.Syntax.Grammar.Productions
LEAN_PATH="$PWD/.work/formal-build/lib/lean" lean --run formal/scripts/ExportGrammar.lean
```

The test compares the terms only, so comments and layout are free, but keep
each definition in the constructor form used here: the test renders the Rust
copies back into this form. `Basic.lean` and `Language.lean` give the
notation its meaning, and `Lookahead.lean` defines the zero-width items
(`nameStatement`, `wordStart`, `notContextScope`) and the operator lookahead.
The parser itself is hand-written Rust; `docs/TESTING.md` (Grammar proofs)
describes how it is checked against this grammar.

## Rules not yet in these definitions

The productions read the token stream that `lexGrammarTokens` in
`Lexer.lean` defines. These rules hold for the parser but are not yet Lean
definitions; they move with the parse trees (`formal/SPEC-PLAN.md`, step 2).
An ordering chain such as `0 <= i < n` needs no rule here: `ordering` takes
exactly one operator, so the chain is not a sentence
(`parse.comparison-chain`).

- A `\` line continuation, which the token stream drops, is accepted only
  between the parts of a command (`parse.line-continuation`).
- A value pipeline stage that is a call uses exactly one `_` placeholder as a
  whole argument, or none (`parse.pipeline-hole`).
- Inside a `match` statement arm or a `with` binding, a `,` ends the statement,
  so a bare command word there cannot contain `,`.
-/

namespace Xsh.Syntax.Grammar

/-- Binding power of `!` and unary `-`: their operand is parsed at
`prefixOperandPrecedence`, so prefix forms bind tighter than every binary
operator. -/
def prefixPrecedence : Nat := 8
/-- Minimum binding power of a prefix operand. -/
def prefixOperandPrecedence : Nat := 9
/-- Binding power of the conversion `value as TYPE`: tighter than every binary
operator and looser than a prefix, so `-n as UInt` converts `-n` and
`a * b as Int` converts `b`. A conversion chains to the left. -/
def conversionPrecedence : Nat := 7
/-- `is` applies to an operand built at this precedence or tighter: it shares
the equality level. -/
def patternTestPrecedence : Nat := 3
/-- The rule every program derives from. -/
def startRule : String := "program"

/-- Every binary operator, loosest first. A higher precedence binds tighter.
Operators of one family chain without grouping, except ordering
(`parse.comparison-chain`); ordering never mixes with equality, membership or
pattern tests (`parse.mixed-comparison`). `continuesLine` says whether a line
that begins with the operator continues the previous line's expression: `-`
can begin a statement, and `/` never continues a line. -/
def binaryOperators : List BinaryOperator := [
  { op := .resultFallback, spelling := "??", first := .tag .questionQuestion, second := none,
    precedence := 1, associativity := .right, family := .fallback, continuesLine := true },
  { op := .or, spelling := "or", first := .keyword .«or», second := none,
    precedence := 1, associativity := .left, family := .logical, continuesLine := true },
  { op := .and, spelling := "and", first := .keyword .«and», second := none,
    precedence := 2, associativity := .left, family := .logical, continuesLine := true },
  { op := .eq, spelling := "==", first := .tag .eqEq, second := none,
    precedence := 3, associativity := .left, family := .equality, continuesLine := true },
  { op := .ne, spelling := "!=", first := .tag .bangEq, second := none,
    precedence := 3, associativity := .left, family := .equality, continuesLine := true },
  { op := .lt, spelling := "<", first := .tag .lt, second := none,
    precedence := 4, associativity := .left, family := .ordering, continuesLine := true },
  { op := .le, spelling := "<=", first := .tag .le, second := none,
    precedence := 4, associativity := .left, family := .ordering, continuesLine := true },
  { op := .gt, spelling := ">", first := .tag .gt, second := none,
    precedence := 4, associativity := .left, family := .ordering, continuesLine := true },
  { op := .ge, spelling := ">=", first := .tag .ge, second := none,
    precedence := 4, associativity := .left, family := .ordering, continuesLine := true },
  { op := .member, spelling := "in", first := .keyword .«in», second := none,
    precedence := 4, associativity := .left, family := .membership, continuesLine := true },
  { op := .notMember, spelling := "not in", first := .keyword .«not», second := some .«in»,
    precedence := 4, associativity := .left, family := .membership, continuesLine := true },
  { op := .add, spelling := "+", first := .tag .plus, second := none,
    precedence := 5, associativity := .left, family := .additive, continuesLine := true },
  { op := .sub, spelling := "-", first := .tag .minus, second := none,
    precedence := 5, associativity := .left, family := .additive, continuesLine := false },
  { op := .mul, spelling := "*", first := .tag .star, second := none,
    precedence := 6, associativity := .left, family := .multiplicative, continuesLine := true },
  { op := .div, spelling := "/", first := .tag .slash, second := none,
    precedence := 6, associativity := .left, family := .multiplicative, continuesLine := false },
  { op := .rem, spelling := "%", first := .tag .percent, second := none,
    precedence := 6, associativity := .left, family := .multiplicative, continuesLine := true },
  { op := .union, spelling := "|", first := .tag .pipe, second := none,
    precedence := 5, associativity := .left, family := .additive, continuesLine := false },
  { op := .intersect, spelling := "&", first := .tag .amp, second := none,
    precedence := 6, associativity := .left, family := .multiplicative, continuesLine := false }
]

-- One definition per rule, named after it.
namespace Production

def «program» : Rule where
  section_ := .programs
  name := "program"
  body :=
    .seq [
      .star (
        .alt [
          .rule "separator",
          .rule "top_level_declaration",
          .rule "compound_statement",
          .seq [
            .rule "simple_statement",
            .rule "separator"
          ]
        ]),
      .opt (
        .rule "simple_statement")
    ]

def «statements» : Rule where
  section_ := .programs
  name := "statements"
  body :=
    .seq [
      .star (
        .alt [
          .rule "separator",
          .rule "compound_statement",
          .seq [
            .rule "simple_statement",
            .rule "separator"
          ]
        ]),
      .opt (
        .rule "simple_statement")
    ]

def «separator» : Rule where
  section_ := .programs
  name := "separator"
  body :=
    .alt [
      .term ⟨.tag .newline, false⟩,
      .term ⟨.tag .semicolon, false⟩
    ]

def «block» : Rule where
  section_ := .programs
  name := "block"
  body :=
    .seq [
      .term ⟨.tag .lBrace, false⟩,
      .star (
        .rule "separator"),
      .opt (
        .rule "block_parameters"),
      .rule "statements",
      .term ⟨.tag .rBrace, false⟩
    ]

def «block_parameters» : Rule where
  section_ := .programs
  name := "block_parameters"
  body :=
    .seq [
      .term ⟨.tag .pipe, false⟩,
      .list true true (
        .rule "binding_name"),
      .term ⟨.tag .pipe, false⟩
    ]

def «top_level_declaration» : Rule where
  section_ := .programs
  name := "top_level_declaration"
  body :=
    .alt [
      .rule "test_declaration",
      .rule "cli_entry"
    ]

def «compound_statement» : Rule where
  section_ := .programs
  name := "compound_statement"
  body :=
    .alt [
      .rule "if_statement",
      .rule "while_statement",
      .rule "for_statement",
      .rule "loop_statement",
      .rule "match_statement",
      .rule "proc_declaration",
      .rule "pure_declaration",
      .rule "stream_declaration",
      .rule "guard_statement",
      .rule "signal_hook",
      .seq [
        .term ⟨.keyword .«export», false⟩,
        .alt [
          .rule "proc_declaration",
          .rule "pure_declaration",
          .rule "stream_declaration",
          .rule "signal_hook"
        ]
      ],
      .rule "without_statement",
      .rule "atomically_statement"
    ]

def «simple_statement» : Rule where
  section_ := .programs
  name := "simple_statement"
  body :=
    .alt [
      .rule "binding",
      .rule "assert_statement",
      .rule "return_statement",
      .rule "yield_statement",
      .rule "defer_statement",
      .rule "break_statement",
      .rule "continue_statement",
      .rule "use_statement",
      .rule "enum_declaration",
      .rule "type_declaration",
      .rule "run_statement",
      .rule "assignment",
      .rule "error_declaration",
      .rule "nominal_type_declaration",
      .seq [
        .term ⟨.keyword .«export», false⟩,
        .alt [
          .seq [
            .alt [
              .term ⟨.keyword .«let», false⟩,
              .term ⟨.keyword .«const», false⟩
            ],
            .rule "binding_rest"
          ],
          .rule "enum_declaration",
          .rule "type_declaration",
          .rule "error_declaration",
          .rule "nominal_type_declaration"
        ]
      ],
      .seq [
        .rule "context_scope",
        .opt (
          .term ⟨.tag .question, false⟩)
      ],
      .seq [
        .rule "tempdir_scope",
        .opt (
          .term ⟨.tag .question, false⟩)
      ],
      .seq [
        .rule "within_scope",
        .opt (
          .term ⟨.tag .question, false⟩)
      ],
      .seq [
        .rule "resource_scope",
        .opt (
          .term ⟨.tag .question, false⟩)
      ],
      .seq [
        .rule "named_command",
        .opt (
          .term ⟨.tag .question, false⟩)
      ],
      .rule "print_statement",
      .rule "expression_statement",
      .rule "guarded_expression_statement",
      .rule "exit_statement",
      .rule "fail_statement",
      .rule "wait_until_statement"
    ]

def «use_statement» : Rule where
  section_ := .declarations
  name := "use_statement"
  body :=
    .seq [
      .term ⟨.keyword .«use», false⟩,
      .term ⟨.name, false⟩,
      .star (
        .seq [
          .term ⟨.tag .dot, false⟩,
          .term ⟨.name, false⟩
        ]),
      .opt (
        .seq [
          .term ⟨.word "as", false⟩,
          .term ⟨.tag .ident, false⟩
        ])
    ]

def «binding» : Rule where
  section_ := .declarations
  name := "binding"
  body :=
    .alt [
      .seq [
        .alt [
          .term ⟨.keyword .«let», false⟩,
          .term ⟨.keyword .«const», false⟩,
          .term ⟨.keyword .«var», false⟩
        ],
        .rule "binding_rest"
      ],
      .rule "var_without_value"
    ]

/-- A `var` of an Optional type may omit its value and starts as `null`: `var found: Path?`. -/
def «var_without_value» : Rule where
  section_ := .declarations
  name := "var_without_value"
  body :=
    .seq [
      .term ⟨.keyword .«var», false⟩,
      .rule "binding_name",
      .term ⟨.tag .colon, false⟩,
      .rule "optional_type"
    ]

def «binding_rest» : Rule where
  section_ := .declarations
  name := "binding_rest"
  body :=
    .seq [
      .rule "binding_target",
      .opt (
        .seq [
          .term ⟨.tag .colon, false⟩,
          .rule "declared_type_expr"
        ]),
      .term ⟨.tag .equals, false⟩,
      .rule "expression_or_run"
    ]

def «binding_target» : Rule where
  section_ := .declarations
  name := "binding_target"
  body :=
    .alt [
      .rule "binding_name",
      .seq [
        .term ⟨.tag .lBrace, false⟩,
        .list true false (
          .rule "destructure_field"),
        .term ⟨.tag .rBrace, false⟩
      ]
    ]

def «destructure_field» : Rule where
  section_ := .declarations
  name := "destructure_field"
  body :=
    .alt [
      .seq [
        .term ⟨.tag .dot, false⟩,
        .term ⟨.tag .dot, true⟩
      ],
      .term ⟨.tag .ident, false⟩,
      .seq [
        .term ⟨.label, false⟩,
        .term ⟨.tag .colon, false⟩,
        .star (
          .term ⟨.tag .newline, false⟩),
        .rule "binding_target"
      ]
    ]

def «type_declaration» : Rule where
  section_ := .declarations
  name := "type_declaration"
  body :=
    .seq [
      .term ⟨.keyword .«type», false⟩,
      .term ⟨.tag .ident, false⟩,
      .opt (
        .alt [
          .seq [
            .term ⟨.tag .lBracket, false⟩,
            .term ⟨.tag .ident, false⟩,
            .star (
              .seq [
                .term ⟨.tag .comma, false⟩,
                .term ⟨.tag .ident, false⟩
              ]),
            .term ⟨.tag .rBracket, false⟩
          ],
          .seq [
            .term ⟨.tag .lt, false⟩,
            .term ⟨.tag .ident, false⟩,
            .star (
              .seq [
                .term ⟨.tag .comma, false⟩,
                .term ⟨.tag .ident, false⟩
              ]),
            .term ⟨.tag .gt, false⟩
          ]
        ]),
      .term ⟨.tag .equals, false⟩,
      .alt [
        .seq [
          .opt (
            .term ⟨.word "exact", false⟩),
          .term ⟨.word "module", false⟩,
          .rule "module_contract"
        ],
        .rule "record_schema",
        .seq [
          .rule "declared_type_expr",
          .opt (
            .rule "int_bounds")
        ]
      ]
    ]

def «int_bounds» : Rule where
  section_ := .declarations
  name := "int_bounds"
  body :=
    .seq [
      .term ⟨.word "range", false⟩,
      .rule "int_bound",
      .term ⟨.tag .dot, false⟩,
      .term ⟨.tag .dot, true⟩,
      .opt (
        .term ⟨.tag .equals, true⟩),
      .rule "int_bound"
    ]

def «int_bound» : Rule where
  section_ := .declarations
  name := "int_bound"
  body :=
    .seq [
      .opt (
        .term ⟨.tag .minus, false⟩),
      .term ⟨.tag .int, false⟩
    ]

def «nominal_type_declaration» : Rule where
  section_ := .declarations
  name := "nominal_type_declaration"
  body :=
    .seq [
      .term ⟨.word "nominal", false⟩,
      .rule "type_declaration"
    ]

def «record_schema» : Rule where
  section_ := .declarations
  name := "record_schema"
  body :=
    .seq [
      .term ⟨.tag .lBrace, false⟩,
      .list true false (
        .rule "schema_field"),
      .term ⟨.tag .rBrace, false⟩
    ]

def «schema_field» : Rule where
  section_ := .declarations
  name := "schema_field"
  body :=
    .seq [
      .term ⟨.label, false⟩,
      .term ⟨.tag .colon, false⟩,
      .rule "type_expr",
      .opt (
        .seq [
          .term ⟨.tag .equals, false⟩,
          .rule "expression"
        ])
    ]

def «module_contract» : Rule where
  section_ := .declarations
  name := "module_contract"
  body :=
    .seq [
      .term ⟨.tag .lBrace, false⟩,
      .star (
        .term ⟨.tag .newline, false⟩),
      .star (
        .seq [
          .rule "contract_entry",
          .star (
            .rule "separator"),
          .opt (
            .seq [
              .term ⟨.tag .comma, false⟩,
              .star (
                .rule "separator")
            ])
        ]),
      .term ⟨.tag .rBrace, false⟩
    ]

def «contract_entry» : Rule where
  section_ := .declarations
  name := "contract_entry"
  body :=
    .seq [
      .term ⟨.keyword .«export», false⟩,
      .opt (
        .term ⟨.word "optional", false⟩),
      .alt [
        .seq [
          .term ⟨.keyword .«proc», false⟩,
          .term ⟨.name, false⟩,
          .seq [
            .term ⟨.tag .lParen, false⟩,
            .rule "parameters",
            .term ⟨.tag .rParen, false⟩
          ],
          .opt (
            .rule "effects"),
          .opt (
            .seq [
              .term ⟨.tag .arrow, false⟩,
              .rule "type_expr"
            ])
        ],
        .seq [
          .term ⟨.keyword .«pure», false⟩,
          .term ⟨.tag .ident, false⟩,
          .seq [
            .term ⟨.tag .lParen, false⟩,
            .rule "parameters",
            .term ⟨.tag .rParen, false⟩
          ],
          .seq [
            .term ⟨.tag .arrow, false⟩,
            .rule "type_expr"
          ]
        ],
        .seq [
          .opt (
            .term ⟨.keyword .«let», false⟩),
          .term ⟨.tag .ident, false⟩,
          .seq [
            .term ⟨.tag .colon, false⟩,
            .rule "type_expr"
          ]
        ]
      ]
    ]

def «enum_declaration» : Rule where
  section_ := .declarations
  name := "enum_declaration"
  body :=
    .seq [
      .term ⟨.keyword .«enum», false⟩,
      .term ⟨.tag .ident, false⟩,
      .alt [
        .seq [
          .term ⟨.tag .lBrace, false⟩,
          .list true true (
            .seq [
              .term ⟨.tag .ident, false⟩,
              .opt (
                .seq [
                  .term ⟨.tag .lParen, false⟩,
                  .list true false (
                    .rule "type_expr"),
                  .term ⟨.tag .rParen, false⟩
                ])
            ]),
          .term ⟨.tag .rBrace, false⟩
        ],
        .seq [
          .term ⟨.tag .colon, false⟩,
          .term ⟨.word "Str", false⟩,
          .term ⟨.tag .lBrace, false⟩,
          .list true true (
            .seq [
              .term ⟨.tag .ident, false⟩,
              .term ⟨.tag .equals, false⟩,
              .rule "expression"
            ]),
          .term ⟨.tag .rBrace, false⟩
        ]
      ]
    ]

def «error_declaration» : Rule where
  section_ := .declarations
  name := "error_declaration"
  body :=
    .seq [
      .term ⟨.word "error", false⟩,
      .term ⟨.tag .ident, false⟩,
      .term ⟨.tag .equals, false⟩,
      .star (
        .term ⟨.tag .newline, false⟩),
      .opt (
        .seq [
          .term ⟨.tag .pipe, false⟩,
          .star (
            .term ⟨.tag .newline, false⟩)
        ]),
      .rule "error_variant",
      .star (
        .seq [
          .term ⟨.tag .pipe, false⟩,
          .star (
            .term ⟨.tag .newline, false⟩),
          .rule "error_variant"
        ])
    ]

def «error_variant» : Rule where
  section_ := .declarations
  name := "error_variant"
  body :=
    .seq [
      .term ⟨.name, false⟩,
      .opt (
        .seq [
          .term ⟨.tag .lParen, false⟩,
          .list true false (
            .seq [
              .term ⟨.label, false⟩,
              .seq [
                .term ⟨.tag .colon, false⟩,
                .rule "type_expr"
              ]
            ]),
          .term ⟨.tag .rParen, false⟩
        ]),
      .opt (
        .seq [
          .term ⟨.tag .colon, false⟩,
          .term ⟨.tag .ident, false⟩,
          .star (
            .seq [
              .term ⟨.tag .comma, false⟩,
              .term ⟨.tag .ident, false⟩
            ])
        ])
    ]

def «proc_declaration» : Rule where
  section_ := .declarations
  name := "proc_declaration"
  body :=
    .seq [
      .term ⟨.keyword .«proc», false⟩,
      .term ⟨.name, false⟩,
      .seq [
        .term ⟨.tag .lParen, false⟩,
        .rule "inferred_parameters",
        .term ⟨.tag .rParen, false⟩
      ],
      .opt (
        .rule "effects"),
      .opt (
        .seq [
          .term ⟨.tag .arrow, false⟩,
          .rule "declared_type_expr"
        ]),
      .rule "block"
    ]

def «pure_declaration» : Rule where
  section_ := .declarations
  name := "pure_declaration"
  body :=
    .seq [
      .term ⟨.keyword .«pure», false⟩,
      .term ⟨.tag .ident, false⟩,
      .seq [
        .term ⟨.tag .lParen, false⟩,
        .rule "inferred_parameters",
        .term ⟨.tag .rParen, false⟩
      ],
      .opt (
        .seq [
          .term ⟨.tag .arrow, false⟩,
          .rule "declared_type_expr"
        ]),
      .rule "block"
    ]

def «stream_declaration» : Rule where
  section_ := .declarations
  name := "stream_declaration"
  body :=
    .seq [
      .term ⟨.keyword .«stream», false⟩,
      .term ⟨.tag .ident, false⟩,
      .seq [
        .term ⟨.tag .lParen, false⟩,
        .rule "inferred_parameters",
        .term ⟨.tag .rParen, false⟩
      ],
      .opt (
        .rule "effects"),
      .opt (
        .seq [
          .term ⟨.tag .arrow, false⟩,
          .rule "declared_type_expr"
        ]),
      .rule "block"
    ]

def «cli_entry» : Rule where
  section_ := .declarations
  name := "cli_entry"
  body :=
    .seq [
      .term ⟨.word "cli", false⟩,
      .term ⟨.word "main", false⟩,
      .star (
        .term ⟨.tag .ident, false⟩),
      .seq [
        .term ⟨.tag .lParen, false⟩,
        .rule "declared_parameters",
        .term ⟨.tag .rParen, false⟩
      ],
      .opt (
        .rule "effects"),
      .opt (
        .seq [
          .term ⟨.tag .arrow, false⟩,
          .rule "declared_type_expr"
        ]),
      .opt (
        .seq [
          .term ⟨.keyword .«with», false⟩,
          .rule "condition_expression"
        ]),
      .rule "block"
    ]

def «test_declaration» : Rule where
  section_ := .declarations
  name := "test_declaration"
  body :=
    .seq [
      .term ⟨.word "test", false⟩,
      .term ⟨.tag .ident, false⟩,
      .opt (
        .rule "effects"),
      .term ⟨.tag .lBrace, false⟩,
      .star (
        .rule "separator"),
      .opt (
        .seq [
          .term ⟨.tag .pipe, false⟩,
          .seq [
            .term ⟨.tag .ident, false⟩,
            .opt (
              .term ⟨.tag .comma, false⟩)
          ],
          .term ⟨.tag .pipe, false⟩
        ]),
      .rule "statements",
      .term ⟨.tag .rBrace, false⟩
    ]

def «inferred_parameters» : Rule where
  section_ := .declarations
  name := "inferred_parameters"
  body :=
    .list true false (
      .alt [
        .rule "declared_parameter",
        .seq [
          .opt (
            .seq [
              .term ⟨.tag .dot, false⟩,
              .term ⟨.tag .dot, true⟩,
              .term ⟨.tag .dot, true⟩
            ]),
          .rule "binding_name",
          .peek [[⟨.tag .comma, false⟩], [⟨.tag .rParen, false⟩]]
        ]
      ])

def «parameters» : Rule where
  section_ := .declarations
  name := "parameters"
  body :=
    .list true false (
      .rule "parameter")

def «parameter» : Rule where
  section_ := .declarations
  name := "parameter"
  body :=
    .alt [
      .seq [
        .rule "binding_name",
        .seq [
          .term ⟨.tag .colon, false⟩,
          .rule "type_expr"
        ],
        .opt (
          .seq [
            .term ⟨.tag .equals, false⟩,
            .rule "expression"
          ])
      ],
      .seq [
        .rule "binding_name",
        .term ⟨.tag .equals, false⟩,
        .rule "expression"
      ],
      .seq [
        .seq [
          .term ⟨.tag .dot, false⟩,
          .term ⟨.tag .dot, true⟩,
          .term ⟨.tag .dot, true⟩
        ],
        .rule "binding_name",
        .seq [
          .term ⟨.tag .colon, false⟩,
          .rule "type_expr"
        ]
      ]
    ]

/-- A parameter of a declared function, whose type is a `declared_type_expr`. -/
def «declared_parameter» : Rule where
  section_ := .declarations
  name := "declared_parameter"
  body :=
    .alt [
      .seq [
        .rule "binding_name",
        .seq [
          .term ⟨.tag .colon, false⟩,
          .rule "declared_type_expr"
        ],
        .opt (
          .seq [
            .term ⟨.tag .equals, false⟩,
            .rule "expression"
          ])
      ],
      .seq [
        .rule "binding_name",
        .term ⟨.tag .equals, false⟩,
        .rule "expression"
      ],
      .seq [
        .seq [
          .term ⟨.tag .dot, false⟩,
          .term ⟨.tag .dot, true⟩,
          .term ⟨.tag .dot, true⟩
        ],
        .rule "binding_name",
        .seq [
          .term ⟨.tag .colon, false⟩,
          .rule "declared_type_expr"
        ]
      ]
    ]

def «declared_parameters» : Rule where
  section_ := .declarations
  name := "declared_parameters"
  body :=
    .list true false (
      .rule "declared_parameter")

def «effects» : Rule where
  section_ := .declarations
  name := "effects"
  body :=
    .seq [
      .term ⟨.tag .lBracket, false⟩,
      .list true false (
        .alt [
          .term ⟨.word "fs", false⟩,
          .term ⟨.word "net", false⟩,
          .term ⟨.word "process", false⟩,
          .term ⟨.word "env", false⟩,
          .term ⟨.word "time", false⟩,
          .term ⟨.word "error", false⟩,
          .term ⟨.word "io", false⟩
        ]),
      .term ⟨.tag .rBracket, false⟩
    ]

def «signal_hook» : Rule where
  section_ := .declarations
  name := "signal_hook"
  body :=
    .seq [
      .term ⟨.word "on", false⟩,
      .alt [
        .term ⟨.name, false⟩,
        .term ⟨.tag .int, false⟩
      ],
      .star (
        .seq [
          .term ⟨.tag .minus, false⟩,
          .term ⟨.tag .minus, true⟩,
          .alt [
            .term ⟨.word "pre-cancel", true⟩
          ],
          .term ⟨.tag .equals, true⟩,
          .term ⟨.tag .duration, true⟩
        ]),
      .rule "effects",
      .rule "block"
    ]

def «assignment» : Rule where
  section_ := .statements
  name := "assignment"
  body :=
    .alt [
      .seq [
        .term ⟨.tag .ident, false⟩,
        .star (
          .alt [
            .seq [
              .term ⟨.tag .dot, false⟩,
              .term ⟨.member, false⟩
            ],
            .seq [
              .term ⟨.tag .lBracket, false⟩,
              .rule "expression",
              .term ⟨.tag .rBracket, false⟩
            ]
          ]),
        .alt [
          .term ⟨.tag .equals, false⟩,
          .seq [
            .alt [
              .term ⟨.tag .plus, false⟩,
              .term ⟨.tag .minus, false⟩,
              .term ⟨.tag .star, false⟩,
              .term ⟨.tag .slash, false⟩,
              .term ⟨.tag .percent, false⟩
            ],
            .term ⟨.tag .equals, true⟩
          ]
        ],
        .rule "guarded_value"
      ],
      .seq [
        .rule "contextual_name",
        .alt [
          .term ⟨.tag .equals, false⟩,
          .seq [
            .alt [
              .term ⟨.tag .plus, false⟩,
              .term ⟨.tag .minus, false⟩,
              .term ⟨.tag .star, false⟩,
              .term ⟨.tag .slash, false⟩,
              .term ⟨.tag .percent, false⟩
            ],
            .term ⟨.tag .equals, true⟩
          ]
        ],
        .rule "guarded_value"
      ],
      .seq [
        .term ⟨.tag .envString, false⟩,
        .term ⟨.tag .equals, false⟩,
        .rule "guarded_value"
      ]
    ]

def «postfix_guard» : Rule where
  section_ := .statements
  name := "postfix_guard"
  body :=
    .seq [
      .alt [
        .term ⟨.keyword .«when», false⟩,
        .term ⟨.keyword .«unless», false⟩
      ],
      .rule "expression"
    ]

/-- `if CONDITION` after a control statement's operand, or after `continue`, means `when CONDITION`: `exit 1 if failed`, `return x if done`, `continue if done`. After a bare `return` or `break`, `if` begins the value. -/
def «if_guard» : Rule where
  section_ := .statements
  name := "if_guard"
  body :=
    .seq [
      .term ⟨.keyword .«if», false⟩,
      .rule "expression"
    ]

def «guarded_value» : Rule where
  section_ := .statements
  name := "guarded_value"
  body :=
    .alt [
      .seq [
        .rule "expression_value",
        .opt (
          .rule "postfix_guard")
      ],
      .seq [
        .rule "run_form",
        .opt (
          .seq [
            .term ⟨.tag .question, false⟩,
            .opt (
              .rule "postfix_guard")
          ])
      ]
    ]

def «return_statement» : Rule where
  section_ := .statements
  name := "return_statement"
  body :=
    .seq [
      .term ⟨.keyword .«return», false⟩,
      .opt (
        .alt [
          .rule "postfix_guard",
          .rule "guarded_value",
          .seq [
            .rule "expression_value",
            .rule "if_guard"
          ]
        ])
    ]

def «yield_statement» : Rule where
  section_ := .statements
  name := "yield_statement"
  body :=
    .seq [
      .term ⟨.keyword .«yield», false⟩,
      .alt [
        .seq [
          .term ⟨.tag .at, false⟩,
          .rule "expression",
          .opt (
            .rule "postfix_guard")
        ],
        .rule "guarded_value"
      ]
    ]

def «break_statement» : Rule where
  section_ := .statements
  name := "break_statement"
  body :=
    .seq [
      .term ⟨.keyword .«break», false⟩,
      .opt (
        .alt [
          .rule "postfix_guard",
          .seq [
            .rule "expression",
            .opt (
              .alt [
                .rule "postfix_guard",
                .rule "if_guard"
              ])
          ]
        ])
    ]

def «exit_statement» : Rule where
  section_ := .statements
  name := "exit_statement"
  body :=
    .seq [
      .nameStatement .command,
      .seq [
        .term ⟨.word "exit", false⟩,
        .line (
          .rule "expression"),
        .opt (
          .alt [
            .rule "postfix_guard",
            .rule "if_guard"
          ])
      ]
    ]

def «fail_statement» : Rule where
  section_ := .statements
  name := "fail_statement"
  body :=
    .seq [
      .nameStatement .command,
      .seq [
        .term ⟨.word "fail", false⟩,
        .line (
          .rule "expression"),
        .opt (
          .alt [
            .rule "postfix_guard",
            .rule "if_guard"
          ])
      ]
    ]

def «wait_until_statement» : Rule where
  section_ := .statements
  name := "wait_until_statement"
  body :=
    .seq [
      .term ⟨.keyword .«wait», false⟩,
      .term ⟨.keyword .«until», false⟩,
      .rule "condition_expression",
      .term ⟨.keyword .«within», false⟩,
      .rule "head_duration",
      .opt (
        .alt [
          .seq [
            .term ⟨.keyword .«every», false⟩,
            .rule "head_duration"
          ],
          .seq [
            .term ⟨.keyword .«backoff», false⟩,
            .rule "backoff_range"
          ]
        ])
    ]

def «continue_statement» : Rule where
  section_ := .statements
  name := "continue_statement"
  body :=
    .seq [
      .term ⟨.keyword .«continue», false⟩,
      .opt (
        .alt [
          .rule "postfix_guard",
          .rule "if_guard"
        ])
    ]

def «defer_statement» : Rule where
  section_ := .statements
  name := "defer_statement"
  body :=
    .seq [
      .alt [
        .term ⟨.keyword .«defer», false⟩,
        .term ⟨.keyword .«errdefer», false⟩
      ],
      .alt [
        .rule "block",
        .seq [
          .not [[⟨.tag .lBrace, false⟩]],
          .rule "expression_or_run"
        ]
      ]
    ]

def «assert_statement» : Rule where
  section_ := .statements
  name := "assert_statement"
  body :=
    .seq [
      .term ⟨.keyword .«assert», false⟩,
      .rule "expression",
      .opt (
        .seq [
          .term ⟨.tag .comma, false⟩,
          .rule "expression"
        ])
    ]

def «expression_statement» : Rule where
  section_ := .statements
  name := "expression_statement"
  body :=
    .seq [
      .alt [
        .seq [
          .not [[⟨.keyword .«run», false⟩, ⟨.tag .dot, true⟩, ⟨.word "status", true⟩], [⟨.keyword .«run», false⟩, ⟨.tag .dot, true⟩, ⟨.word "text", true⟩], [⟨.keyword .«run», false⟩, ⟨.tag .dot, true⟩, ⟨.word "bytes", true⟩], [⟨.keyword .«run», false⟩, ⟨.tag .dot, true⟩, ⟨.word "capture", true⟩], [⟨.keyword .«run», false⟩, ⟨.tag .dot, true⟩, ⟨.keyword .«stream», true⟩], [⟨.keyword .«run», false⟩, ⟨.tag .dot, true⟩, ⟨.word "builtin", true⟩]],
          .peek [[⟨.keyword .«run», false⟩, ⟨.tag .rParen, false⟩], [⟨.keyword .«run», false⟩, ⟨.tag .rBracket, false⟩], [⟨.keyword .«run», false⟩, ⟨.tag .rBrace, false⟩], [⟨.keyword .«run», false⟩, ⟨.tag .comma, false⟩], [⟨.keyword .«run», false⟩, ⟨.tag .semicolon, false⟩], [⟨.keyword .«run», false⟩, ⟨.tag .newline, false⟩], [⟨.keyword .«run», false⟩, ⟨.tag .eqEq, false⟩], [⟨.keyword .«run», false⟩, ⟨.tag .bangEq, false⟩], [⟨.keyword .«run», false⟩, ⟨.tag .questionQuestion, false⟩], [⟨.keyword .«run», false⟩, ⟨.tag .question, false⟩], [⟨.keyword .«run», false⟩, ⟨.tag .pipeGt, false⟩], [⟨.keyword .«run», false⟩, ⟨.tag .plus, false⟩], [⟨.keyword .«run», false⟩, ⟨.tag .star, false⟩], [⟨.keyword .«run», false⟩, ⟨.tag .percent, false⟩], [⟨.keyword .«run», false⟩, ⟨.tag .lt, false⟩], [⟨.keyword .«run», false⟩, ⟨.tag .gt, false⟩], [⟨.keyword .«run», false⟩, ⟨.tag .le, false⟩], [⟨.keyword .«run», false⟩, ⟨.tag .ge, false⟩], [⟨.keyword .«run», false⟩, ⟨.keyword .«and», false⟩], [⟨.keyword .«run», false⟩, ⟨.keyword .«or», false⟩], [⟨.keyword .«run», false⟩, ⟨.tag .dot, true⟩], [⟨.keyword .«stream», false⟩, ⟨.tag .rParen, false⟩], [⟨.keyword .«stream», false⟩, ⟨.tag .rBracket, false⟩], [⟨.keyword .«stream», false⟩, ⟨.tag .rBrace, false⟩], [⟨.keyword .«stream», false⟩, ⟨.tag .comma, false⟩], [⟨.keyword .«stream», false⟩, ⟨.tag .semicolon, false⟩], [⟨.keyword .«stream», false⟩, ⟨.tag .newline, false⟩], [⟨.keyword .«stream», false⟩, ⟨.tag .eqEq, false⟩], [⟨.keyword .«stream», false⟩, ⟨.tag .bangEq, false⟩], [⟨.keyword .«stream», false⟩, ⟨.tag .questionQuestion, false⟩], [⟨.keyword .«stream», false⟩, ⟨.tag .question, false⟩], [⟨.keyword .«stream», false⟩, ⟨.tag .pipeGt, false⟩], [⟨.keyword .«stream», false⟩, ⟨.tag .plus, false⟩], [⟨.keyword .«stream», false⟩, ⟨.tag .star, false⟩], [⟨.keyword .«stream», false⟩, ⟨.tag .percent, false⟩], [⟨.keyword .«stream», false⟩, ⟨.tag .lt, false⟩], [⟨.keyword .«stream», false⟩, ⟨.tag .gt, false⟩], [⟨.keyword .«stream», false⟩, ⟨.tag .le, false⟩], [⟨.keyword .«stream», false⟩, ⟨.tag .ge, false⟩], [⟨.keyword .«stream», false⟩, ⟨.keyword .«and», false⟩], [⟨.keyword .«stream», false⟩, ⟨.keyword .«or», false⟩], [⟨.keyword .«stream», false⟩, ⟨.tag .dot, true⟩], [⟨.keyword .«stream», false⟩, ⟨.tag .lBracket, true⟩], [⟨.keyword .«type», false⟩, ⟨.tag .rParen, false⟩], [⟨.keyword .«type», false⟩, ⟨.tag .rBracket, false⟩], [⟨.keyword .«type», false⟩, ⟨.tag .rBrace, false⟩], [⟨.keyword .«type», false⟩, ⟨.tag .comma, false⟩], [⟨.keyword .«type», false⟩, ⟨.tag .semicolon, false⟩], [⟨.keyword .«type», false⟩, ⟨.tag .newline, false⟩], [⟨.keyword .«type», false⟩, ⟨.tag .eqEq, false⟩], [⟨.keyword .«type», false⟩, ⟨.tag .bangEq, false⟩], [⟨.keyword .«type», false⟩, ⟨.tag .questionQuestion, false⟩], [⟨.keyword .«type», false⟩, ⟨.tag .question, false⟩], [⟨.keyword .«type», false⟩, ⟨.tag .pipeGt, false⟩], [⟨.keyword .«type», false⟩, ⟨.tag .plus, false⟩], [⟨.keyword .«type», false⟩, ⟨.tag .star, false⟩], [⟨.keyword .«type», false⟩, ⟨.tag .percent, false⟩], [⟨.keyword .«type», false⟩, ⟨.tag .lt, false⟩], [⟨.keyword .«type», false⟩, ⟨.tag .gt, false⟩], [⟨.keyword .«type», false⟩, ⟨.tag .le, false⟩], [⟨.keyword .«type», false⟩, ⟨.tag .ge, false⟩], [⟨.keyword .«type», false⟩, ⟨.keyword .«and», false⟩], [⟨.keyword .«type», false⟩, ⟨.keyword .«or», false⟩], [⟨.keyword .«type», false⟩, ⟨.tag .dot, true⟩], [⟨.keyword .«type», false⟩, ⟨.tag .lBracket, true⟩], [⟨.keyword .«match», false⟩, ⟨.tag .rParen, false⟩], [⟨.keyword .«match», false⟩, ⟨.tag .rBracket, false⟩], [⟨.keyword .«match», false⟩, ⟨.tag .rBrace, false⟩], [⟨.keyword .«match», false⟩, ⟨.tag .comma, false⟩], [⟨.keyword .«match», false⟩, ⟨.tag .semicolon, false⟩], [⟨.keyword .«match», false⟩, ⟨.tag .newline, false⟩], [⟨.keyword .«match», false⟩, ⟨.tag .eqEq, false⟩], [⟨.keyword .«match», false⟩, ⟨.tag .bangEq, false⟩], [⟨.keyword .«match», false⟩, ⟨.tag .questionQuestion, false⟩], [⟨.keyword .«match», false⟩, ⟨.tag .question, false⟩], [⟨.keyword .«match», false⟩, ⟨.tag .pipeGt, false⟩], [⟨.keyword .«match», false⟩, ⟨.tag .plus, false⟩], [⟨.keyword .«match», false⟩, ⟨.tag .star, false⟩], [⟨.keyword .«match», false⟩, ⟨.tag .percent, false⟩], [⟨.keyword .«match», false⟩, ⟨.tag .lt, false⟩], [⟨.keyword .«match», false⟩, ⟨.tag .gt, false⟩], [⟨.keyword .«match», false⟩, ⟨.tag .le, false⟩], [⟨.keyword .«match», false⟩, ⟨.tag .ge, false⟩], [⟨.keyword .«match», false⟩, ⟨.keyword .«and», false⟩], [⟨.keyword .«match», false⟩, ⟨.keyword .«or», false⟩], [⟨.keyword .«match», false⟩, ⟨.tag .dot, true⟩], [⟨.keyword .«match», false⟩, ⟨.tag .lBracket, true⟩], [⟨.keyword .«retry», false⟩, ⟨.tag .rParen, false⟩], [⟨.keyword .«retry», false⟩, ⟨.tag .rBracket, false⟩], [⟨.keyword .«retry», false⟩, ⟨.tag .rBrace, false⟩], [⟨.keyword .«retry», false⟩, ⟨.tag .comma, false⟩], [⟨.keyword .«retry», false⟩, ⟨.tag .semicolon, false⟩], [⟨.keyword .«retry», false⟩, ⟨.tag .newline, false⟩], [⟨.keyword .«retry», false⟩, ⟨.tag .eqEq, false⟩], [⟨.keyword .«retry», false⟩, ⟨.tag .bangEq, false⟩], [⟨.keyword .«retry», false⟩, ⟨.tag .questionQuestion, false⟩], [⟨.keyword .«retry», false⟩, ⟨.tag .question, false⟩], [⟨.keyword .«retry», false⟩, ⟨.tag .pipeGt, false⟩], [⟨.keyword .«retry», false⟩, ⟨.tag .plus, false⟩], [⟨.keyword .«retry», false⟩, ⟨.tag .star, false⟩], [⟨.keyword .«retry», false⟩, ⟨.tag .percent, false⟩], [⟨.keyword .«retry», false⟩, ⟨.tag .lt, false⟩], [⟨.keyword .«retry», false⟩, ⟨.tag .gt, false⟩], [⟨.keyword .«retry», false⟩, ⟨.tag .le, false⟩], [⟨.keyword .«retry», false⟩, ⟨.tag .ge, false⟩], [⟨.keyword .«retry», false⟩, ⟨.keyword .«and», false⟩], [⟨.keyword .«retry», false⟩, ⟨.keyword .«or», false⟩], [⟨.keyword .«retry», false⟩, ⟨.tag .dot, true⟩], [⟨.keyword .«loop», false⟩, ⟨.tag .rParen, false⟩], [⟨.keyword .«loop», false⟩, ⟨.tag .rBracket, false⟩], [⟨.keyword .«loop», false⟩, ⟨.tag .rBrace, false⟩], [⟨.keyword .«loop», false⟩, ⟨.tag .comma, false⟩], [⟨.keyword .«loop», false⟩, ⟨.tag .semicolon, false⟩], [⟨.keyword .«loop», false⟩, ⟨.tag .newline, false⟩], [⟨.keyword .«loop», false⟩, ⟨.tag .eqEq, false⟩], [⟨.keyword .«loop», false⟩, ⟨.tag .bangEq, false⟩], [⟨.keyword .«loop», false⟩, ⟨.tag .questionQuestion, false⟩], [⟨.keyword .«loop», false⟩, ⟨.tag .question, false⟩], [⟨.keyword .«loop», false⟩, ⟨.tag .pipeGt, false⟩], [⟨.keyword .«loop», false⟩, ⟨.tag .plus, false⟩], [⟨.keyword .«loop», false⟩, ⟨.tag .star, false⟩], [⟨.keyword .«loop», false⟩, ⟨.tag .percent, false⟩], [⟨.keyword .«loop», false⟩, ⟨.tag .lt, false⟩], [⟨.keyword .«loop», false⟩, ⟨.tag .gt, false⟩], [⟨.keyword .«loop», false⟩, ⟨.tag .le, false⟩], [⟨.keyword .«loop», false⟩, ⟨.tag .ge, false⟩], [⟨.keyword .«loop», false⟩, ⟨.keyword .«and», false⟩], [⟨.keyword .«loop», false⟩, ⟨.keyword .«or», false⟩], [⟨.keyword .«loop», false⟩, ⟨.tag .dot, true⟩], [⟨.keyword .«loop», false⟩, ⟨.tag .lBracket, true⟩], [⟨.keyword .«spawn», false⟩, ⟨.tag .rParen, false⟩], [⟨.keyword .«spawn», false⟩, ⟨.tag .rBracket, false⟩], [⟨.keyword .«spawn», false⟩, ⟨.tag .rBrace, false⟩], [⟨.keyword .«spawn», false⟩, ⟨.tag .comma, false⟩], [⟨.keyword .«spawn», false⟩, ⟨.tag .semicolon, false⟩], [⟨.keyword .«spawn», false⟩, ⟨.tag .newline, false⟩], [⟨.keyword .«spawn», false⟩, ⟨.tag .eqEq, false⟩], [⟨.keyword .«spawn», false⟩, ⟨.tag .bangEq, false⟩], [⟨.keyword .«spawn», false⟩, ⟨.tag .questionQuestion, false⟩], [⟨.keyword .«spawn», false⟩, ⟨.tag .question, false⟩], [⟨.keyword .«spawn», false⟩, ⟨.tag .pipeGt, false⟩], [⟨.keyword .«spawn», false⟩, ⟨.tag .plus, false⟩], [⟨.keyword .«spawn», false⟩, ⟨.tag .star, false⟩], [⟨.keyword .«spawn», false⟩, ⟨.tag .percent, false⟩], [⟨.keyword .«spawn», false⟩, ⟨.tag .lt, false⟩], [⟨.keyword .«spawn», false⟩, ⟨.tag .gt, false⟩], [⟨.keyword .«spawn», false⟩, ⟨.tag .le, false⟩], [⟨.keyword .«spawn», false⟩, ⟨.tag .ge, false⟩], [⟨.keyword .«spawn», false⟩, ⟨.keyword .«and», false⟩], [⟨.keyword .«spawn», false⟩, ⟨.keyword .«or», false⟩], [⟨.keyword .«spawn», false⟩, ⟨.tag .dot, true⟩], [⟨.keyword .«spawn», false⟩, ⟨.tag .lBracket, true⟩]]
        ],
        .not [[⟨.keyword .«let», false⟩], [⟨.keyword .«const», false⟩], [⟨.keyword .«var», false⟩], [⟨.keyword .«assert», false⟩], [⟨.keyword .«if», false⟩], [⟨.keyword .«while», false⟩], [⟨.keyword .«for», false⟩], [⟨.keyword .«loop», false⟩], [⟨.keyword .«return», false⟩], [⟨.keyword .«yield», false⟩], [⟨.keyword .«defer», false⟩], [⟨.keyword .«errdefer», false⟩], [⟨.keyword .«break», false⟩], [⟨.keyword .«continue», false⟩], [⟨.keyword .«match», false⟩], [⟨.keyword .«proc», false⟩], [⟨.keyword .«pure», false⟩], [⟨.keyword .«stream», false⟩], [⟨.keyword .«use», false⟩], [⟨.keyword .«guard», false⟩], [⟨.keyword .«with», false⟩], [⟨.keyword .«enum», false⟩], [⟨.keyword .«type», false⟩], [⟨.keyword .«export», false⟩], [⟨.keyword .«run», false⟩], [⟨.word "test", false⟩, ⟨.name, false⟩], [⟨.word "on", false⟩, ⟨.name, false⟩], [⟨.word "on", false⟩, ⟨.tag .int, false⟩], [⟨.word "cli", false⟩, ⟨.tag .ident, false⟩, ⟨.tag .lParen, false⟩], [⟨.word "error", false⟩, ⟨.name, false⟩, ⟨.tag .equals, false⟩], [⟨.word "nominal", false⟩, ⟨.keyword .«type», false⟩], [⟨.word "exit", false⟩, ⟨.tag .question, false⟩], [⟨.word "fail", false⟩, ⟨.tag .question, false⟩]]
      ],
      .nameStatement .expression,
      .rule "expression",
      .opt (
        .term ⟨.tag .question, false⟩)
    ]

def «guarded_expression_statement» : Rule where
  section_ := .statements
  name := "guarded_expression_statement"
  body :=
    .seq [
      .alt [
        .seq [
          .not [[⟨.keyword .«run», false⟩, ⟨.tag .dot, true⟩, ⟨.word "status", true⟩], [⟨.keyword .«run», false⟩, ⟨.tag .dot, true⟩, ⟨.word "text", true⟩], [⟨.keyword .«run», false⟩, ⟨.tag .dot, true⟩, ⟨.word "bytes", true⟩], [⟨.keyword .«run», false⟩, ⟨.tag .dot, true⟩, ⟨.word "capture", true⟩], [⟨.keyword .«run», false⟩, ⟨.tag .dot, true⟩, ⟨.keyword .«stream», true⟩], [⟨.keyword .«run», false⟩, ⟨.tag .dot, true⟩, ⟨.word "builtin", true⟩]],
          .peek [[⟨.keyword .«run», false⟩, ⟨.tag .rParen, false⟩], [⟨.keyword .«run», false⟩, ⟨.tag .rBracket, false⟩], [⟨.keyword .«run», false⟩, ⟨.tag .rBrace, false⟩], [⟨.keyword .«run», false⟩, ⟨.tag .comma, false⟩], [⟨.keyword .«run», false⟩, ⟨.tag .semicolon, false⟩], [⟨.keyword .«run», false⟩, ⟨.tag .newline, false⟩], [⟨.keyword .«run», false⟩, ⟨.tag .eqEq, false⟩], [⟨.keyword .«run», false⟩, ⟨.tag .bangEq, false⟩], [⟨.keyword .«run», false⟩, ⟨.tag .questionQuestion, false⟩], [⟨.keyword .«run», false⟩, ⟨.tag .question, false⟩], [⟨.keyword .«run», false⟩, ⟨.tag .pipeGt, false⟩], [⟨.keyword .«run», false⟩, ⟨.tag .plus, false⟩], [⟨.keyword .«run», false⟩, ⟨.tag .star, false⟩], [⟨.keyword .«run», false⟩, ⟨.tag .percent, false⟩], [⟨.keyword .«run», false⟩, ⟨.tag .lt, false⟩], [⟨.keyword .«run», false⟩, ⟨.tag .gt, false⟩], [⟨.keyword .«run», false⟩, ⟨.tag .le, false⟩], [⟨.keyword .«run», false⟩, ⟨.tag .ge, false⟩], [⟨.keyword .«run», false⟩, ⟨.keyword .«and», false⟩], [⟨.keyword .«run», false⟩, ⟨.keyword .«or», false⟩], [⟨.keyword .«run», false⟩, ⟨.tag .dot, true⟩], [⟨.keyword .«stream», false⟩, ⟨.tag .rParen, false⟩], [⟨.keyword .«stream», false⟩, ⟨.tag .rBracket, false⟩], [⟨.keyword .«stream», false⟩, ⟨.tag .rBrace, false⟩], [⟨.keyword .«stream», false⟩, ⟨.tag .comma, false⟩], [⟨.keyword .«stream», false⟩, ⟨.tag .semicolon, false⟩], [⟨.keyword .«stream», false⟩, ⟨.tag .newline, false⟩], [⟨.keyword .«stream», false⟩, ⟨.tag .eqEq, false⟩], [⟨.keyword .«stream», false⟩, ⟨.tag .bangEq, false⟩], [⟨.keyword .«stream», false⟩, ⟨.tag .questionQuestion, false⟩], [⟨.keyword .«stream», false⟩, ⟨.tag .question, false⟩], [⟨.keyword .«stream», false⟩, ⟨.tag .pipeGt, false⟩], [⟨.keyword .«stream», false⟩, ⟨.tag .plus, false⟩], [⟨.keyword .«stream», false⟩, ⟨.tag .star, false⟩], [⟨.keyword .«stream», false⟩, ⟨.tag .percent, false⟩], [⟨.keyword .«stream», false⟩, ⟨.tag .lt, false⟩], [⟨.keyword .«stream», false⟩, ⟨.tag .gt, false⟩], [⟨.keyword .«stream», false⟩, ⟨.tag .le, false⟩], [⟨.keyword .«stream», false⟩, ⟨.tag .ge, false⟩], [⟨.keyword .«stream», false⟩, ⟨.keyword .«and», false⟩], [⟨.keyword .«stream», false⟩, ⟨.keyword .«or», false⟩], [⟨.keyword .«stream», false⟩, ⟨.tag .dot, true⟩], [⟨.keyword .«stream», false⟩, ⟨.tag .lBracket, true⟩], [⟨.keyword .«type», false⟩, ⟨.tag .rParen, false⟩], [⟨.keyword .«type», false⟩, ⟨.tag .rBracket, false⟩], [⟨.keyword .«type», false⟩, ⟨.tag .rBrace, false⟩], [⟨.keyword .«type», false⟩, ⟨.tag .comma, false⟩], [⟨.keyword .«type», false⟩, ⟨.tag .semicolon, false⟩], [⟨.keyword .«type», false⟩, ⟨.tag .newline, false⟩], [⟨.keyword .«type», false⟩, ⟨.tag .eqEq, false⟩], [⟨.keyword .«type», false⟩, ⟨.tag .bangEq, false⟩], [⟨.keyword .«type», false⟩, ⟨.tag .questionQuestion, false⟩], [⟨.keyword .«type», false⟩, ⟨.tag .question, false⟩], [⟨.keyword .«type», false⟩, ⟨.tag .pipeGt, false⟩], [⟨.keyword .«type», false⟩, ⟨.tag .plus, false⟩], [⟨.keyword .«type», false⟩, ⟨.tag .star, false⟩], [⟨.keyword .«type», false⟩, ⟨.tag .percent, false⟩], [⟨.keyword .«type», false⟩, ⟨.tag .lt, false⟩], [⟨.keyword .«type», false⟩, ⟨.tag .gt, false⟩], [⟨.keyword .«type», false⟩, ⟨.tag .le, false⟩], [⟨.keyword .«type», false⟩, ⟨.tag .ge, false⟩], [⟨.keyword .«type», false⟩, ⟨.keyword .«and», false⟩], [⟨.keyword .«type», false⟩, ⟨.keyword .«or», false⟩], [⟨.keyword .«type», false⟩, ⟨.tag .dot, true⟩], [⟨.keyword .«type», false⟩, ⟨.tag .lBracket, true⟩], [⟨.keyword .«match», false⟩, ⟨.tag .rParen, false⟩], [⟨.keyword .«match», false⟩, ⟨.tag .rBracket, false⟩], [⟨.keyword .«match», false⟩, ⟨.tag .rBrace, false⟩], [⟨.keyword .«match», false⟩, ⟨.tag .comma, false⟩], [⟨.keyword .«match», false⟩, ⟨.tag .semicolon, false⟩], [⟨.keyword .«match», false⟩, ⟨.tag .newline, false⟩], [⟨.keyword .«match», false⟩, ⟨.tag .eqEq, false⟩], [⟨.keyword .«match», false⟩, ⟨.tag .bangEq, false⟩], [⟨.keyword .«match», false⟩, ⟨.tag .questionQuestion, false⟩], [⟨.keyword .«match», false⟩, ⟨.tag .question, false⟩], [⟨.keyword .«match», false⟩, ⟨.tag .pipeGt, false⟩], [⟨.keyword .«match», false⟩, ⟨.tag .plus, false⟩], [⟨.keyword .«match», false⟩, ⟨.tag .star, false⟩], [⟨.keyword .«match», false⟩, ⟨.tag .percent, false⟩], [⟨.keyword .«match», false⟩, ⟨.tag .lt, false⟩], [⟨.keyword .«match», false⟩, ⟨.tag .gt, false⟩], [⟨.keyword .«match», false⟩, ⟨.tag .le, false⟩], [⟨.keyword .«match», false⟩, ⟨.tag .ge, false⟩], [⟨.keyword .«match», false⟩, ⟨.keyword .«and», false⟩], [⟨.keyword .«match», false⟩, ⟨.keyword .«or», false⟩], [⟨.keyword .«match», false⟩, ⟨.tag .dot, true⟩], [⟨.keyword .«match», false⟩, ⟨.tag .lBracket, true⟩], [⟨.keyword .«retry», false⟩, ⟨.tag .rParen, false⟩], [⟨.keyword .«retry», false⟩, ⟨.tag .rBracket, false⟩], [⟨.keyword .«retry», false⟩, ⟨.tag .rBrace, false⟩], [⟨.keyword .«retry», false⟩, ⟨.tag .comma, false⟩], [⟨.keyword .«retry», false⟩, ⟨.tag .semicolon, false⟩], [⟨.keyword .«retry», false⟩, ⟨.tag .newline, false⟩], [⟨.keyword .«retry», false⟩, ⟨.tag .eqEq, false⟩], [⟨.keyword .«retry», false⟩, ⟨.tag .bangEq, false⟩], [⟨.keyword .«retry», false⟩, ⟨.tag .questionQuestion, false⟩], [⟨.keyword .«retry», false⟩, ⟨.tag .question, false⟩], [⟨.keyword .«retry», false⟩, ⟨.tag .pipeGt, false⟩], [⟨.keyword .«retry», false⟩, ⟨.tag .plus, false⟩], [⟨.keyword .«retry», false⟩, ⟨.tag .star, false⟩], [⟨.keyword .«retry», false⟩, ⟨.tag .percent, false⟩], [⟨.keyword .«retry», false⟩, ⟨.tag .lt, false⟩], [⟨.keyword .«retry», false⟩, ⟨.tag .gt, false⟩], [⟨.keyword .«retry», false⟩, ⟨.tag .le, false⟩], [⟨.keyword .«retry», false⟩, ⟨.tag .ge, false⟩], [⟨.keyword .«retry», false⟩, ⟨.keyword .«and», false⟩], [⟨.keyword .«retry», false⟩, ⟨.keyword .«or», false⟩], [⟨.keyword .«retry», false⟩, ⟨.tag .dot, true⟩], [⟨.keyword .«loop», false⟩, ⟨.tag .rParen, false⟩], [⟨.keyword .«loop», false⟩, ⟨.tag .rBracket, false⟩], [⟨.keyword .«loop», false⟩, ⟨.tag .rBrace, false⟩], [⟨.keyword .«loop», false⟩, ⟨.tag .comma, false⟩], [⟨.keyword .«loop», false⟩, ⟨.tag .semicolon, false⟩], [⟨.keyword .«loop», false⟩, ⟨.tag .newline, false⟩], [⟨.keyword .«loop», false⟩, ⟨.tag .eqEq, false⟩], [⟨.keyword .«loop», false⟩, ⟨.tag .bangEq, false⟩], [⟨.keyword .«loop», false⟩, ⟨.tag .questionQuestion, false⟩], [⟨.keyword .«loop», false⟩, ⟨.tag .question, false⟩], [⟨.keyword .«loop», false⟩, ⟨.tag .pipeGt, false⟩], [⟨.keyword .«loop», false⟩, ⟨.tag .plus, false⟩], [⟨.keyword .«loop», false⟩, ⟨.tag .star, false⟩], [⟨.keyword .«loop», false⟩, ⟨.tag .percent, false⟩], [⟨.keyword .«loop», false⟩, ⟨.tag .lt, false⟩], [⟨.keyword .«loop», false⟩, ⟨.tag .gt, false⟩], [⟨.keyword .«loop», false⟩, ⟨.tag .le, false⟩], [⟨.keyword .«loop», false⟩, ⟨.tag .ge, false⟩], [⟨.keyword .«loop», false⟩, ⟨.keyword .«and», false⟩], [⟨.keyword .«loop», false⟩, ⟨.keyword .«or», false⟩], [⟨.keyword .«loop», false⟩, ⟨.tag .dot, true⟩], [⟨.keyword .«loop», false⟩, ⟨.tag .lBracket, true⟩], [⟨.keyword .«spawn», false⟩, ⟨.tag .rParen, false⟩], [⟨.keyword .«spawn», false⟩, ⟨.tag .rBracket, false⟩], [⟨.keyword .«spawn», false⟩, ⟨.tag .rBrace, false⟩], [⟨.keyword .«spawn», false⟩, ⟨.tag .comma, false⟩], [⟨.keyword .«spawn», false⟩, ⟨.tag .semicolon, false⟩], [⟨.keyword .«spawn», false⟩, ⟨.tag .newline, false⟩], [⟨.keyword .«spawn», false⟩, ⟨.tag .eqEq, false⟩], [⟨.keyword .«spawn», false⟩, ⟨.tag .bangEq, false⟩], [⟨.keyword .«spawn», false⟩, ⟨.tag .questionQuestion, false⟩], [⟨.keyword .«spawn», false⟩, ⟨.tag .question, false⟩], [⟨.keyword .«spawn», false⟩, ⟨.tag .pipeGt, false⟩], [⟨.keyword .«spawn», false⟩, ⟨.tag .plus, false⟩], [⟨.keyword .«spawn», false⟩, ⟨.tag .star, false⟩], [⟨.keyword .«spawn», false⟩, ⟨.tag .percent, false⟩], [⟨.keyword .«spawn», false⟩, ⟨.tag .lt, false⟩], [⟨.keyword .«spawn», false⟩, ⟨.tag .gt, false⟩], [⟨.keyword .«spawn», false⟩, ⟨.tag .le, false⟩], [⟨.keyword .«spawn», false⟩, ⟨.tag .ge, false⟩], [⟨.keyword .«spawn», false⟩, ⟨.keyword .«and», false⟩], [⟨.keyword .«spawn», false⟩, ⟨.keyword .«or», false⟩], [⟨.keyword .«spawn», false⟩, ⟨.tag .dot, true⟩], [⟨.keyword .«spawn», false⟩, ⟨.tag .lBracket, true⟩]]
        ],
        .not [[⟨.keyword .«let», false⟩], [⟨.keyword .«const», false⟩], [⟨.keyword .«var», false⟩], [⟨.keyword .«assert», false⟩], [⟨.keyword .«if», false⟩], [⟨.keyword .«while», false⟩], [⟨.keyword .«for», false⟩], [⟨.keyword .«loop», false⟩], [⟨.keyword .«return», false⟩], [⟨.keyword .«yield», false⟩], [⟨.keyword .«defer», false⟩], [⟨.keyword .«errdefer», false⟩], [⟨.keyword .«break», false⟩], [⟨.keyword .«continue», false⟩], [⟨.keyword .«match», false⟩], [⟨.keyword .«proc», false⟩], [⟨.keyword .«pure», false⟩], [⟨.keyword .«stream», false⟩], [⟨.keyword .«use», false⟩], [⟨.keyword .«guard», false⟩], [⟨.keyword .«with», false⟩], [⟨.keyword .«enum», false⟩], [⟨.keyword .«type», false⟩], [⟨.keyword .«export», false⟩], [⟨.keyword .«run», false⟩], [⟨.word "test", false⟩, ⟨.name, false⟩], [⟨.word "on", false⟩, ⟨.name, false⟩], [⟨.word "on", false⟩, ⟨.tag .int, false⟩], [⟨.word "cli", false⟩, ⟨.tag .ident, false⟩, ⟨.tag .lParen, false⟩], [⟨.word "error", false⟩, ⟨.name, false⟩, ⟨.tag .equals, false⟩], [⟨.word "nominal", false⟩, ⟨.keyword .«type», false⟩], [⟨.word "exit", false⟩, ⟨.tag .question, false⟩], [⟨.word "fail", false⟩, ⟨.tag .question, false⟩], [⟨.name, false⟩, ⟨.keyword .«when», false⟩], [⟨.name, false⟩, ⟨.keyword .«unless», false⟩], [⟨.keyword .«within», false⟩], [⟨.word "tempdir", false⟩, ⟨.tag .ident, false⟩, ⟨.tag .lBrace, false⟩]]
      ],
      .nameStatement .expression,
      .rule "expression",
      .rule "postfix_guard"
    ]

def «if_statement» : Rule where
  section_ := .statements
  name := "if_statement"
  body :=
    .seq [
      .term ⟨.keyword .«if», false⟩,
      .rule "condition",
      .rule "block",
      .star (
        .seq [
          .star (
            .term ⟨.tag .newline, false⟩),
          .term ⟨.keyword .«else», false⟩,
          .term ⟨.keyword .«if», false⟩,
          .rule "condition",
          .rule "block"
        ]),
      .opt (
        .seq [
          .star (
            .term ⟨.tag .newline, false⟩),
          .term ⟨.keyword .«else», false⟩,
          .rule "block"
        ])
    ]

def «condition» : Rule where
  section_ := .statements
  name := "condition"
  body :=
    .seq [
      .not [[⟨.tag .lBracket, false⟩, ⟨.tag .dollarIdent, false⟩], [⟨.tag .lBracket, false⟩, ⟨.tag .dollarLBrace, false⟩], [⟨.tag .lBracket, false⟩, ⟨.tag .minus, false⟩, ⟨.tag .ident, true⟩], [⟨.tag .lBracket, false⟩, ⟨.tag .lBracket, false⟩, ⟨.tag .dollarIdent, false⟩], [⟨.tag .lBracket, false⟩, ⟨.tag .lBracket, false⟩, ⟨.tag .dollarLBrace, false⟩], [⟨.tag .lBracket, false⟩, ⟨.tag .lBracket, false⟩, ⟨.tag .minus, false⟩, ⟨.tag .ident, true⟩]],
      .alt [
        .seq [
          .term ⟨.keyword .«let», false⟩,
          .star (
            .term ⟨.tag .newline, false⟩),
          .rule "pattern",
          .star (
            .term ⟨.tag .newline, false⟩),
          .term ⟨.tag .equals, false⟩,
          .star (
            .term ⟨.tag .newline, false⟩),
          .rule "condition_expression"
        ],
        .rule "condition_expression"
      ]
    ]

def «while_statement» : Rule where
  section_ := .statements
  name := "while_statement"
  body :=
    .seq [
      .term ⟨.keyword .«while», false⟩,
      .rule "condition",
      .rule "block"
    ]

def «for_statement» : Rule where
  section_ := .statements
  name := "for_statement"
  body :=
    .seq [
      .term ⟨.keyword .«for», false⟩,
      .opt (
        .seq [
          .term ⟨.tag .ident, false⟩,
          .term ⟨.tag .comma, false⟩
        ]),
      .rule "loop_target",
      .term ⟨.keyword .«in», false⟩,
      .rule "condition_expression",
      .rule "block"
    ]

def «loop_target» : Rule where
  section_ := .statements
  name := "loop_target"
  body :=
    .alt [
      .rule "binding_target",
      .seq [
        .term ⟨.tag .lParen, false⟩,
        .term ⟨.tag .ident, false⟩,
        .term ⟨.tag .comma, false⟩,
        .term ⟨.tag .ident, false⟩,
        .term ⟨.tag .rParen, false⟩
      ]
    ]

def «loop_statement» : Rule where
  section_ := .statements
  name := "loop_statement"
  body :=
    .seq [
      .term ⟨.keyword .«loop», false⟩,
      .rule "block"
    ]

def «without_statement» : Rule where
  section_ := .statements
  name := "without_statement"
  body :=
    .seq [
      .term ⟨.word "without", false⟩,
      .line (
        .seq [
          .alt [
            .term ⟨.word "fs", false⟩,
            .term ⟨.word "net", false⟩,
            .term ⟨.word "process", false⟩,
            .term ⟨.word "env", false⟩,
            .term ⟨.word "time", false⟩,
            .term ⟨.word "error", false⟩,
            .term ⟨.word "io", false⟩
          ],
          .star (
            .seq [
              .term ⟨.tag .comma, false⟩,
              .alt [
                .term ⟨.word "fs", false⟩,
                .term ⟨.word "net", false⟩,
                .term ⟨.word "process", false⟩,
                .term ⟨.word "env", false⟩,
                .term ⟨.word "time", false⟩,
                .term ⟨.word "error", false⟩,
                .term ⟨.word "io", false⟩
              ]
            ])
        ]),
      .rule "block"
    ]

def «atomically_statement» : Rule where
  section_ := .statements
  name := "atomically_statement"
  body :=
    .seq [
      .term ⟨.keyword .«atomically», false⟩,
      .term ⟨.word "replace", false⟩,
      .rule "condition_expression",
      .term ⟨.word "as", false⟩,
      .term ⟨.tag .ident, false⟩,
      .rule "block"
    ]

def «match_statement» : Rule where
  section_ := .statements
  name := "match_statement"
  body :=
    .seq [
      .term ⟨.keyword .«match», false⟩,
      .rule "condition_expression",
      .term ⟨.tag .lBrace, false⟩,
      .star (
        .alt [
          .rule "separator",
          .seq [
            .rule "arm_head",
            .rule "arm_body"
          ]
        ]),
      .opt (
        .alt [
          .seq [
            .rule "arm_head",
            .rule "arm_statement"
          ],
          .seq [
            .rule "else_arm_head",
            .alt [
              .rule "arm_body",
              .rule "arm_statement"
            ],
            .star (
              .rule "separator")
          ]
        ]),
      .term ⟨.tag .rBrace, false⟩
    ]

def «arm_head» : Rule where
  section_ := .statements
  name := "arm_head"
  body :=
    .seq [
      .not [[⟨.tag .dot, false⟩, ⟨.tag .ident, false⟩]],
      .rule "pattern",
      .opt (
        .seq [
          .term ⟨.keyword .«if», false⟩,
          .rule "expression"
        ]),
      .term ⟨.tag .fatArrow, false⟩
    ]

def «else_arm_head» : Rule where
  section_ := .statements
  name := "else_arm_head"
  body :=
    .seq [
      .term ⟨.keyword .«else», false⟩,
      .term ⟨.tag .fatArrow, false⟩
    ]

def «arm_body» : Rule where
  section_ := .statements
  name := "arm_body"
  body :=
    .alt [
      .seq [
        .alt [
          .rule "block",
          .rule "compound_statement"
        ],
        .opt (
          .term ⟨.tag .comma, false⟩)
      ],
      .seq [
        .rule "arm_statement",
        .rule "separator"
      ],
      .seq [
        .not [[⟨.keyword .«assert», false⟩], [⟨.word "error", false⟩, ⟨.tag .ident, false⟩, ⟨.tag .equals, false⟩], [⟨.keyword .«export», false⟩, ⟨.word "error", false⟩]],
        .rule "arm_statement",
        .term ⟨.tag .comma, false⟩
      ]
    ]

def «arm_statement» : Rule where
  section_ := .statements
  name := "arm_statement"
  body :=
    .alt [
      .seq [
        .not [[⟨.tag .lBrace, false⟩]],
        .rule "simple_statement"
      ],
      .seq [
        .peek [[⟨.tag .lBrace, false⟩, ⟨.tag .dot, false⟩, ⟨.tag .dot, false⟩], [⟨.tag .lBrace, false⟩, ⟨.tag .lBracket, false⟩], [⟨.tag .lBrace, false⟩, ⟨.label, false⟩, ⟨.tag .colon, false⟩], [⟨.tag .lBrace, false⟩, ⟨.label, false⟩, ⟨.tag .dot, false⟩], [⟨.tag .lBrace, false⟩, ⟨.tag .string, false⟩, ⟨.tag .colon, false⟩], [⟨.tag .lBrace, false⟩, ⟨.tag .newline, false⟩, ⟨.tag .dot, false⟩, ⟨.tag .dot, false⟩], [⟨.tag .lBrace, false⟩, ⟨.tag .newline, false⟩, ⟨.tag .lBracket, false⟩], [⟨.tag .lBrace, false⟩, ⟨.tag .newline, false⟩, ⟨.label, false⟩, ⟨.tag .colon, false⟩], [⟨.tag .lBrace, false⟩, ⟨.tag .newline, false⟩, ⟨.label, false⟩, ⟨.tag .dot, false⟩], [⟨.tag .lBrace, false⟩, ⟨.tag .newline, false⟩, ⟨.tag .string, false⟩, ⟨.tag .colon, false⟩]],
        .rule "record_expression",
        .opt (
          .term ⟨.tag .question, false⟩)
      ]
    ]

def «guard_statement» : Rule where
  section_ := .statements
  name := "guard_statement"
  body :=
    .seq [
      .term ⟨.keyword .«guard», false⟩,
      .alt [
        .seq [
          .not [[⟨.keyword .«let», false⟩]],
          .rule "guard_condition",
          .term ⟨.keyword .«else», false⟩,
          .rule "block"
        ],
        .seq [
          .term ⟨.keyword .«let», false⟩,
          .rule "binding_target",
          .opt (
            .seq [
              .term ⟨.tag .colon, false⟩,
              .rule "type_expr"
            ]),
          .term ⟨.tag .equals, false⟩,
          .alt [
            .rule "expression_item",
            .seq [
              .rule "run_form",
              .term ⟨.tag .question, false⟩
            ]
          ],
          .term ⟨.keyword .«else», false⟩,
          .star (
            .term ⟨.tag .newline, false⟩),
          .rule "block"
        ]
      ]
    ]

def «guard_condition» : Rule where
  section_ := .statements
  name := "guard_condition"
  body :=
    .seq [
      .not [[⟨.tag .lBracket, false⟩, ⟨.tag .dollarIdent, false⟩], [⟨.tag .lBracket, false⟩, ⟨.tag .dollarLBrace, false⟩], [⟨.tag .lBracket, false⟩, ⟨.tag .minus, false⟩, ⟨.tag .ident, true⟩], [⟨.tag .lBracket, false⟩, ⟨.tag .lBracket, false⟩, ⟨.tag .dollarIdent, false⟩], [⟨.tag .lBracket, false⟩, ⟨.tag .lBracket, false⟩, ⟨.tag .dollarLBrace, false⟩], [⟨.tag .lBracket, false⟩, ⟨.tag .lBracket, false⟩, ⟨.tag .minus, false⟩, ⟨.tag .ident, true⟩]],
      .rule "expression"
    ]

def «expression_value» : Rule where
  section_ := .expressions
  name := "expression_value"
  body :=
    .seq [
      .alt [
        .seq [
          .not [[⟨.keyword .«run», false⟩, ⟨.tag .dot, true⟩, ⟨.word "status", true⟩], [⟨.keyword .«run», false⟩, ⟨.tag .dot, true⟩, ⟨.word "text", true⟩], [⟨.keyword .«run», false⟩, ⟨.tag .dot, true⟩, ⟨.word "bytes", true⟩], [⟨.keyword .«run», false⟩, ⟨.tag .dot, true⟩, ⟨.word "capture", true⟩], [⟨.keyword .«run», false⟩, ⟨.tag .dot, true⟩, ⟨.keyword .«stream», true⟩], [⟨.keyword .«run», false⟩, ⟨.tag .dot, true⟩, ⟨.word "builtin", true⟩]],
          .peek [[⟨.keyword .«run», false⟩, ⟨.tag .rParen, false⟩], [⟨.keyword .«run», false⟩, ⟨.tag .rBracket, false⟩], [⟨.keyword .«run», false⟩, ⟨.tag .rBrace, false⟩], [⟨.keyword .«run», false⟩, ⟨.tag .comma, false⟩], [⟨.keyword .«run», false⟩, ⟨.tag .semicolon, false⟩], [⟨.keyword .«run», false⟩, ⟨.tag .newline, false⟩], [⟨.keyword .«run», false⟩, ⟨.tag .eqEq, false⟩], [⟨.keyword .«run», false⟩, ⟨.tag .bangEq, false⟩], [⟨.keyword .«run», false⟩, ⟨.tag .questionQuestion, false⟩], [⟨.keyword .«run», false⟩, ⟨.tag .question, false⟩], [⟨.keyword .«run», false⟩, ⟨.tag .pipeGt, false⟩], [⟨.keyword .«run», false⟩, ⟨.tag .plus, false⟩], [⟨.keyword .«run», false⟩, ⟨.tag .star, false⟩], [⟨.keyword .«run», false⟩, ⟨.tag .percent, false⟩], [⟨.keyword .«run», false⟩, ⟨.tag .lt, false⟩], [⟨.keyword .«run», false⟩, ⟨.tag .gt, false⟩], [⟨.keyword .«run», false⟩, ⟨.tag .le, false⟩], [⟨.keyword .«run», false⟩, ⟨.tag .ge, false⟩], [⟨.keyword .«run», false⟩, ⟨.keyword .«and», false⟩], [⟨.keyword .«run», false⟩, ⟨.keyword .«or», false⟩], [⟨.keyword .«run», false⟩, ⟨.tag .dot, true⟩], [⟨.keyword .«stream», false⟩, ⟨.tag .rParen, false⟩], [⟨.keyword .«stream», false⟩, ⟨.tag .rBracket, false⟩], [⟨.keyword .«stream», false⟩, ⟨.tag .rBrace, false⟩], [⟨.keyword .«stream», false⟩, ⟨.tag .comma, false⟩], [⟨.keyword .«stream», false⟩, ⟨.tag .semicolon, false⟩], [⟨.keyword .«stream», false⟩, ⟨.tag .newline, false⟩], [⟨.keyword .«stream», false⟩, ⟨.tag .eqEq, false⟩], [⟨.keyword .«stream», false⟩, ⟨.tag .bangEq, false⟩], [⟨.keyword .«stream», false⟩, ⟨.tag .questionQuestion, false⟩], [⟨.keyword .«stream», false⟩, ⟨.tag .question, false⟩], [⟨.keyword .«stream», false⟩, ⟨.tag .pipeGt, false⟩], [⟨.keyword .«stream», false⟩, ⟨.tag .plus, false⟩], [⟨.keyword .«stream», false⟩, ⟨.tag .star, false⟩], [⟨.keyword .«stream», false⟩, ⟨.tag .percent, false⟩], [⟨.keyword .«stream», false⟩, ⟨.tag .lt, false⟩], [⟨.keyword .«stream», false⟩, ⟨.tag .gt, false⟩], [⟨.keyword .«stream», false⟩, ⟨.tag .le, false⟩], [⟨.keyword .«stream», false⟩, ⟨.tag .ge, false⟩], [⟨.keyword .«stream», false⟩, ⟨.keyword .«and», false⟩], [⟨.keyword .«stream», false⟩, ⟨.keyword .«or», false⟩], [⟨.keyword .«stream», false⟩, ⟨.tag .dot, true⟩], [⟨.keyword .«stream», false⟩, ⟨.tag .lBracket, true⟩], [⟨.keyword .«type», false⟩, ⟨.tag .rParen, false⟩], [⟨.keyword .«type», false⟩, ⟨.tag .rBracket, false⟩], [⟨.keyword .«type», false⟩, ⟨.tag .rBrace, false⟩], [⟨.keyword .«type», false⟩, ⟨.tag .comma, false⟩], [⟨.keyword .«type», false⟩, ⟨.tag .semicolon, false⟩], [⟨.keyword .«type», false⟩, ⟨.tag .newline, false⟩], [⟨.keyword .«type», false⟩, ⟨.tag .eqEq, false⟩], [⟨.keyword .«type», false⟩, ⟨.tag .bangEq, false⟩], [⟨.keyword .«type», false⟩, ⟨.tag .questionQuestion, false⟩], [⟨.keyword .«type», false⟩, ⟨.tag .question, false⟩], [⟨.keyword .«type», false⟩, ⟨.tag .pipeGt, false⟩], [⟨.keyword .«type», false⟩, ⟨.tag .plus, false⟩], [⟨.keyword .«type», false⟩, ⟨.tag .star, false⟩], [⟨.keyword .«type», false⟩, ⟨.tag .percent, false⟩], [⟨.keyword .«type», false⟩, ⟨.tag .lt, false⟩], [⟨.keyword .«type», false⟩, ⟨.tag .gt, false⟩], [⟨.keyword .«type», false⟩, ⟨.tag .le, false⟩], [⟨.keyword .«type», false⟩, ⟨.tag .ge, false⟩], [⟨.keyword .«type», false⟩, ⟨.keyword .«and», false⟩], [⟨.keyword .«type», false⟩, ⟨.keyword .«or», false⟩], [⟨.keyword .«type», false⟩, ⟨.tag .dot, true⟩], [⟨.keyword .«type», false⟩, ⟨.tag .lBracket, true⟩], [⟨.keyword .«match», false⟩, ⟨.tag .rParen, false⟩], [⟨.keyword .«match», false⟩, ⟨.tag .rBracket, false⟩], [⟨.keyword .«match», false⟩, ⟨.tag .rBrace, false⟩], [⟨.keyword .«match», false⟩, ⟨.tag .comma, false⟩], [⟨.keyword .«match», false⟩, ⟨.tag .semicolon, false⟩], [⟨.keyword .«match», false⟩, ⟨.tag .newline, false⟩], [⟨.keyword .«match», false⟩, ⟨.tag .eqEq, false⟩], [⟨.keyword .«match», false⟩, ⟨.tag .bangEq, false⟩], [⟨.keyword .«match», false⟩, ⟨.tag .questionQuestion, false⟩], [⟨.keyword .«match», false⟩, ⟨.tag .question, false⟩], [⟨.keyword .«match», false⟩, ⟨.tag .pipeGt, false⟩], [⟨.keyword .«match», false⟩, ⟨.tag .plus, false⟩], [⟨.keyword .«match», false⟩, ⟨.tag .star, false⟩], [⟨.keyword .«match», false⟩, ⟨.tag .percent, false⟩], [⟨.keyword .«match», false⟩, ⟨.tag .lt, false⟩], [⟨.keyword .«match», false⟩, ⟨.tag .gt, false⟩], [⟨.keyword .«match», false⟩, ⟨.tag .le, false⟩], [⟨.keyword .«match», false⟩, ⟨.tag .ge, false⟩], [⟨.keyword .«match», false⟩, ⟨.keyword .«and», false⟩], [⟨.keyword .«match», false⟩, ⟨.keyword .«or», false⟩], [⟨.keyword .«match», false⟩, ⟨.tag .dot, true⟩], [⟨.keyword .«match», false⟩, ⟨.tag .lBracket, true⟩], [⟨.keyword .«retry», false⟩, ⟨.tag .rParen, false⟩], [⟨.keyword .«retry», false⟩, ⟨.tag .rBracket, false⟩], [⟨.keyword .«retry», false⟩, ⟨.tag .rBrace, false⟩], [⟨.keyword .«retry», false⟩, ⟨.tag .comma, false⟩], [⟨.keyword .«retry», false⟩, ⟨.tag .semicolon, false⟩], [⟨.keyword .«retry», false⟩, ⟨.tag .newline, false⟩], [⟨.keyword .«retry», false⟩, ⟨.tag .eqEq, false⟩], [⟨.keyword .«retry», false⟩, ⟨.tag .bangEq, false⟩], [⟨.keyword .«retry», false⟩, ⟨.tag .questionQuestion, false⟩], [⟨.keyword .«retry», false⟩, ⟨.tag .question, false⟩], [⟨.keyword .«retry», false⟩, ⟨.tag .pipeGt, false⟩], [⟨.keyword .«retry», false⟩, ⟨.tag .plus, false⟩], [⟨.keyword .«retry», false⟩, ⟨.tag .star, false⟩], [⟨.keyword .«retry», false⟩, ⟨.tag .percent, false⟩], [⟨.keyword .«retry», false⟩, ⟨.tag .lt, false⟩], [⟨.keyword .«retry», false⟩, ⟨.tag .gt, false⟩], [⟨.keyword .«retry», false⟩, ⟨.tag .le, false⟩], [⟨.keyword .«retry», false⟩, ⟨.tag .ge, false⟩], [⟨.keyword .«retry», false⟩, ⟨.keyword .«and», false⟩], [⟨.keyword .«retry», false⟩, ⟨.keyword .«or», false⟩], [⟨.keyword .«retry», false⟩, ⟨.tag .dot, true⟩], [⟨.keyword .«loop», false⟩, ⟨.tag .rParen, false⟩], [⟨.keyword .«loop», false⟩, ⟨.tag .rBracket, false⟩], [⟨.keyword .«loop», false⟩, ⟨.tag .rBrace, false⟩], [⟨.keyword .«loop», false⟩, ⟨.tag .comma, false⟩], [⟨.keyword .«loop», false⟩, ⟨.tag .semicolon, false⟩], [⟨.keyword .«loop», false⟩, ⟨.tag .newline, false⟩], [⟨.keyword .«loop», false⟩, ⟨.tag .eqEq, false⟩], [⟨.keyword .«loop», false⟩, ⟨.tag .bangEq, false⟩], [⟨.keyword .«loop», false⟩, ⟨.tag .questionQuestion, false⟩], [⟨.keyword .«loop», false⟩, ⟨.tag .question, false⟩], [⟨.keyword .«loop», false⟩, ⟨.tag .pipeGt, false⟩], [⟨.keyword .«loop», false⟩, ⟨.tag .plus, false⟩], [⟨.keyword .«loop», false⟩, ⟨.tag .star, false⟩], [⟨.keyword .«loop», false⟩, ⟨.tag .percent, false⟩], [⟨.keyword .«loop», false⟩, ⟨.tag .lt, false⟩], [⟨.keyword .«loop», false⟩, ⟨.tag .gt, false⟩], [⟨.keyword .«loop», false⟩, ⟨.tag .le, false⟩], [⟨.keyword .«loop», false⟩, ⟨.tag .ge, false⟩], [⟨.keyword .«loop», false⟩, ⟨.keyword .«and», false⟩], [⟨.keyword .«loop», false⟩, ⟨.keyword .«or», false⟩], [⟨.keyword .«loop», false⟩, ⟨.tag .dot, true⟩], [⟨.keyword .«loop», false⟩, ⟨.tag .lBracket, true⟩], [⟨.keyword .«spawn», false⟩, ⟨.tag .rParen, false⟩], [⟨.keyword .«spawn», false⟩, ⟨.tag .rBracket, false⟩], [⟨.keyword .«spawn», false⟩, ⟨.tag .rBrace, false⟩], [⟨.keyword .«spawn», false⟩, ⟨.tag .comma, false⟩], [⟨.keyword .«spawn», false⟩, ⟨.tag .semicolon, false⟩], [⟨.keyword .«spawn», false⟩, ⟨.tag .newline, false⟩], [⟨.keyword .«spawn», false⟩, ⟨.tag .eqEq, false⟩], [⟨.keyword .«spawn», false⟩, ⟨.tag .bangEq, false⟩], [⟨.keyword .«spawn», false⟩, ⟨.tag .questionQuestion, false⟩], [⟨.keyword .«spawn», false⟩, ⟨.tag .question, false⟩], [⟨.keyword .«spawn», false⟩, ⟨.tag .pipeGt, false⟩], [⟨.keyword .«spawn», false⟩, ⟨.tag .plus, false⟩], [⟨.keyword .«spawn», false⟩, ⟨.tag .star, false⟩], [⟨.keyword .«spawn», false⟩, ⟨.tag .percent, false⟩], [⟨.keyword .«spawn», false⟩, ⟨.tag .lt, false⟩], [⟨.keyword .«spawn», false⟩, ⟨.tag .gt, false⟩], [⟨.keyword .«spawn», false⟩, ⟨.tag .le, false⟩], [⟨.keyword .«spawn», false⟩, ⟨.tag .ge, false⟩], [⟨.keyword .«spawn», false⟩, ⟨.keyword .«and», false⟩], [⟨.keyword .«spawn», false⟩, ⟨.keyword .«or», false⟩], [⟨.keyword .«spawn», false⟩, ⟨.tag .dot, true⟩], [⟨.keyword .«spawn», false⟩, ⟨.tag .lBracket, true⟩]]
        ],
        .not [[⟨.keyword .«run», false⟩]]
      ],
      .rule "expression_item"
    ]

def «expression_or_run» : Rule where
  section_ := .expressions
  name := "expression_or_run"
  body :=
    .alt [
      .rule "expression_value",
      .seq [
        .rule "run_form",
        .opt (
          .term ⟨.tag .question, false⟩)
      ],
      .seq [
        .rule "run_form",
        .opt (
          .term ⟨.tag .question, false⟩),
        .plus (
          .seq [
            .term ⟨.tag .pipeGt, false⟩,
            .rule "pipe_stage"
          ]),
        .opt (
          .seq [
            .term ⟨.tag .question, false⟩,
            .peek [[⟨.tag .newline, false⟩], [⟨.tag .semicolon, false⟩], [⟨.tag .comma, false⟩], [⟨.tag .rParen, false⟩], [⟨.tag .rBracket, false⟩], [⟨.tag .rBrace, false⟩]]
          ])
      ]
    ]

def «expression» : Rule where
  section_ := .expressions
  name := "expression"
  body :=
    .seq [
      .rule "logical",
      .star (
        .seq [
          .term ⟨.tag .pipeGt, false⟩,
          .rule "pipe_stage"
        ])
    ]

def «logical» : Rule where
  section_ := .expressions
  name := "logical"
  body :=
    .seq [
      .rule "conjunction",
      .star (
        .seq [
          .alt [
            .alt [
              .term ⟨.tag .questionQuestion, false⟩
            ],
            .term ⟨.keyword .«or», false⟩
          ],
          .star (
            .term ⟨.tag .newline, false⟩),
          .rule "conjunction"
        ])
    ]

def «conjunction» : Rule where
  section_ := .expressions
  name := "conjunction"
  body :=
    .seq [
      .rule "equality",
      .star (
        .seq [
          .term ⟨.keyword .«and», false⟩,
          .star (
            .term ⟨.tag .newline, false⟩),
          .rule "equality"
        ])
    ]

def «equality» : Rule where
  section_ := .expressions
  name := "equality"
  body :=
    .alt [
      .rule "ordering",
      .seq [
        .rule "equality_operand",
        .star (
          .alt [
            .seq [
              .alt [
                .term ⟨.tag .eqEq, false⟩,
                .term ⟨.tag .bangEq, false⟩
              ],
              .star (
                .term ⟨.tag .newline, false⟩),
              .rule "equality_operand"
            ],
            .seq [
              .term ⟨.word "is", false⟩,
              .star (
                .term ⟨.tag .newline, false⟩),
              .rule "test_pattern"
            ]
          ])
      ]
    ]

def «pipe_stage» : Rule where
  section_ := .expressions
  name := "pipe_stage"
  body :=
    .alt [
      .rule "stream_stage",
      .rule "value_stage"
    ]

def «value_stage» : Rule where
  section_ := .expressions
  name := "value_stage"
  body :=
    .seq [
      .not [[⟨.word "where", false⟩], [⟨.word "map", false⟩], [⟨.word "par-map", false⟩], [⟨.word "each", false⟩], [⟨.word "batch", false⟩], [⟨.word "sort", false⟩], [⟨.word "sort-by", false⟩], [⟨.word "take", false⟩], [⟨.word "drop", false⟩], [⟨.word "first", false⟩], [⟨.word "last", false⟩], [⟨.word "unique-by", false⟩], [⟨.word "enumerate", false⟩], [⟨.word "zip", false⟩], [⟨.word "range", false⟩], [⟨.word "repeat", false⟩], [⟨.word "tee", false⟩], [⟨.word "sum", false⟩], [⟨.word "min", false⟩], [⟨.word "max", false⟩], [⟨.word "group-by", false⟩], [⟨.word "fold", false⟩], [⟨.word "reduce", false⟩], [⟨.word "flat-map", false⟩], [⟨.word "any", false⟩], [⟨.word "all", false⟩], [⟨.word "shuffle", false⟩], [⟨.word "table", false⟩, ⟨.tag .dot, true⟩, ⟨.word "print", true⟩], [⟨.word "text", false⟩, ⟨.tag .dot, true⟩, ⟨.word "lines", true⟩], [⟨.word "bytes", false⟩, ⟨.tag .dot, true⟩, ⟨.word "chunks", true⟩], [⟨.word "json", false⟩, ⟨.tag .dot, true⟩, ⟨.word "lines", true⟩], [⟨.word "json", false⟩, ⟨.tag .dot, true⟩, ⟨.keyword .«stream», true⟩], [⟨.word "count", false⟩], [⟨.word "collect", false⟩], [⟨.word "reduce-by", false⟩]],
      .rule "stage_expression"
    ]

def «stage_expression» : Rule where
  section_ := .expressions
  name := "stage_expression"
  body :=
    .rule "logical"

def «stream_stage» : Rule where
  section_ := .expressions
  name := "stream_stage"
  body :=
    .alt [
      .seq [
        .alt [
          .term ⟨.word "where", false⟩,
          .term ⟨.word "map", false⟩,
          .term ⟨.word "par-map", false⟩,
          .term ⟨.word "each", false⟩,
          .term ⟨.word "sort-by", false⟩,
          .term ⟨.word "unique-by", false⟩,
          .term ⟨.word "tee", false⟩,
          .term ⟨.word "group-by", false⟩,
          .term ⟨.word "flat-map", false⟩,
          .term ⟨.word "any", false⟩,
          .term ⟨.word "all", false⟩
        ],
        .alt [
          .seq [
            .term ⟨.tag .lParen, false⟩,
            .rule "call_arguments",
            .term ⟨.tag .rParen, false⟩
          ],
          .not [[⟨.tag .lParen, false⟩]]
        ],
        .alt [
          .seq [
            .rule "block",
            .seq [
              .star (
                .rule "postfix"),
              .rule "logical_tail"
            ]
          ],
          .seq [
            .not [[⟨.tag .lBrace, false⟩]],
            .rule "stage_expression"
          ],
          .rule "stage_end"
        ]
      ],
      .seq [
        .alt [
          .term ⟨.word "batch", false⟩,
          .term ⟨.word "fold", false⟩,
          .term ⟨.word "reduce", false⟩,
          .term ⟨.word "count", false⟩,
          .term ⟨.word "collect", false⟩,
          .term ⟨.word "reduce-by", false⟩
        ],
        .alt [
          .seq [
            .term ⟨.tag .lParen, false⟩,
            .rule "call_arguments",
            .term ⟨.tag .rParen, false⟩
          ],
          .not [[⟨.tag .lParen, false⟩]]
        ],
        .alt [
          .seq [
            .rule "block",
            .seq [
              .star (
                .rule "postfix"),
              .rule "logical_tail"
            ]
          ],
          .seq [
            .not [[⟨.tag .lBrace, false⟩]],
            .seq [
              .star (
                .rule "postfix"),
              .rule "logical_tail"
            ]
          ]
        ]
      ],
      .seq [
        .alt [
          .term ⟨.word "sort", false⟩,
          .term ⟨.word "take", false⟩,
          .term ⟨.word "drop", false⟩,
          .term ⟨.word "first", false⟩,
          .term ⟨.word "last", false⟩,
          .term ⟨.word "enumerate", false⟩,
          .term ⟨.word "zip", false⟩,
          .term ⟨.word "range", false⟩,
          .term ⟨.word "repeat", false⟩,
          .term ⟨.word "sum", false⟩,
          .term ⟨.word "min", false⟩,
          .term ⟨.word "max", false⟩,
          .term ⟨.word "shuffle", false⟩,
          .seq [
            .term ⟨.word "table", false⟩,
            .term ⟨.tag .dot, true⟩,
            .term ⟨.word "print", true⟩
          ],
          .seq [
            .term ⟨.word "text", false⟩,
            .term ⟨.tag .dot, true⟩,
            .term ⟨.word "lines", true⟩
          ],
          .seq [
            .term ⟨.word "bytes", false⟩,
            .term ⟨.tag .dot, true⟩,
            .term ⟨.word "chunks", true⟩
          ],
          .seq [
            .term ⟨.word "json", false⟩,
            .term ⟨.tag .dot, true⟩,
            .term ⟨.word "lines", true⟩
          ],
          .seq [
            .term ⟨.word "json", false⟩,
            .term ⟨.tag .dot, true⟩,
            .term ⟨.keyword .«stream», true⟩
          ]
        ],
        .alt [
          .seq [
            .term ⟨.tag .lParen, false⟩,
            .rule "call_arguments",
            .term ⟨.tag .rParen, false⟩
          ],
          .not [[⟨.tag .lParen, false⟩]]
        ],
        .seq [
          .star (
            .rule "postfix"),
          .rule "logical_tail"
        ]
      ]
    ]

def «equality_tail» : Rule where
  section_ := .expressions
  name := "equality_tail"
  body :=
    .alt [
      .seq [
        .rule "additive_tail",
        .alt [
          .term ⟨.tag .lt, false⟩,
          .term ⟨.tag .le, false⟩,
          .term ⟨.tag .gt, false⟩,
          .term ⟨.tag .ge, false⟩
        ],
        .star (
          .term ⟨.tag .newline, false⟩),
        .rule "additive"
      ],
      .seq [
        .rule "additive_tail",
        .star (
          .seq [
            .alt [
              .term ⟨.keyword .«in», false⟩,
              .seq [
                .term ⟨.keyword .«not», false⟩,
                .term ⟨.keyword .«in», false⟩
              ]
            ],
            .star (
              .term ⟨.tag .newline, false⟩),
            .rule "additive"
          ]),
        .star (
          .alt [
            .seq [
              .alt [
                .term ⟨.tag .eqEq, false⟩,
                .term ⟨.tag .bangEq, false⟩
              ],
              .star (
                .term ⟨.tag .newline, false⟩),
              .rule "equality_operand"
            ],
            .seq [
              .term ⟨.word "is", false⟩,
              .star (
                .term ⟨.tag .newline, false⟩),
              .rule "test_pattern"
            ]
          ])
      ]
    ]

def «conjunction_tail» : Rule where
  section_ := .expressions
  name := "conjunction_tail"
  body :=
    .seq [
      .rule "equality_tail",
      .star (
        .seq [
          .term ⟨.keyword .«and», false⟩,
          .star (
            .term ⟨.tag .newline, false⟩),
          .rule "equality"
        ])
    ]

def «logical_tail» : Rule where
  section_ := .expressions
  name := "logical_tail"
  body :=
    .seq [
      .rule "conjunction_tail",
      .star (
        .seq [
          .alt [
            .alt [
              .term ⟨.tag .questionQuestion, false⟩
            ],
            .term ⟨.keyword .«or», false⟩
          ],
          .star (
            .term ⟨.tag .newline, false⟩),
          .rule "conjunction"
        ])
    ]

def «equality_operand» : Rule where
  section_ := .expressions
  name := "equality_operand"
  body :=
    .alt [
      .rule "membership",
      .rule "additive"
    ]

def «ordering» : Rule where
  section_ := .expressions
  name := "ordering"
  body :=
    .seq [
      .rule "additive",
      .alt [
        .term ⟨.tag .lt, false⟩,
        .term ⟨.tag .le, false⟩,
        .term ⟨.tag .gt, false⟩,
        .term ⟨.tag .ge, false⟩
      ],
      .star (
        .term ⟨.tag .newline, false⟩),
      .rule "additive"
    ]

def «membership» : Rule where
  section_ := .expressions
  name := "membership"
  body :=
    .seq [
      .rule "additive",
      .plus (
        .seq [
          .alt [
            .term ⟨.keyword .«in», false⟩,
            .seq [
              .term ⟨.keyword .«not», false⟩,
              .term ⟨.keyword .«in», false⟩
            ]
          ],
          .star (
            .term ⟨.tag .newline, false⟩),
          .rule "additive"
        ])
    ]

def «additive» : Rule where
  section_ := .expressions
  name := "additive"
  body :=
    .seq [
      .rule "multiplicative",
      .star (
        .seq [
          .alt [
            .term ⟨.tag .plus, false⟩,
            .term ⟨.tag .minus, false⟩,
            .term ⟨.tag .pipe, false⟩
          ],
          .star (
            .term ⟨.tag .newline, false⟩),
          .rule "multiplicative"
        ])
    ]

def «multiplicative» : Rule where
  section_ := .expressions
  name := "multiplicative"
  body :=
    .seq [
      .rule "conversion",
      .star (
        .seq [
          .alt [
            .term ⟨.tag .star, false⟩,
            .term ⟨.tag .slash, false⟩,
            .term ⟨.tag .percent, false⟩,
            .term ⟨.tag .amp, false⟩
          ],
          .star (
            .term ⟨.tag .newline, false⟩),
          .rule "conversion"
        ])
    ]

def «conversion» : Rule where
  section_ := .expressions
  name := "conversion"
  body :=
    .seq [
      .rule "unary",
      .rule "conversion_tail"
    ]

def «conversion_tail» : Rule where
  section_ := .expressions
  name := "conversion_tail"
  body :=
    .star (
      .seq [
        .term ⟨.word "as", false⟩,
        .rule "conversion_type"
      ])

def «unary» : Rule where
  section_ := .expressions
  name := "unary"
  body :=
    .alt [
      .seq [
        .term ⟨.keyword .«try», false⟩,
        .not [[⟨.tag .lBrace, false⟩], [⟨.keyword .«run», false⟩]],
        .rule "unary"
      ],
      .seq [
        .alt [
          .term ⟨.tag .bang, false⟩,
          .term ⟨.tag .minus, false⟩
        ],
        .rule "unary"
      ],
      .seq [
        .rule "primary",
        .star (
          .rule "postfix")
      ]
    ]

def «postfix» : Rule where
  section_ := .expressions
  name := "postfix"
  body :=
    .alt [
      .seq [
        .term ⟨.tag .dot, false⟩,
        .rule "member_access"
      ],
      .seq [
        .term ⟨.tag .question, false⟩,
        .term ⟨.tag .dot, true⟩,
        .rule "member_access"
      ],
      .seq [
        .term ⟨.tag .lBracket, false⟩,
        .rule "index",
        .term ⟨.tag .rBracket, false⟩
      ],
      .seq [
        .term ⟨.tag .question, true⟩,
        .term ⟨.tag .lBracket, true⟩,
        .rule "index",
        .term ⟨.tag .rBracket, false⟩
      ],
      .seq [
        .term ⟨.tag .lParen, false⟩,
        .rule "call_arguments",
        .term ⟨.tag .rParen, false⟩
      ],
      .seq [
        .term ⟨.tag .question, true⟩
      ]
    ]

def «member_access» : Rule where
  section_ := .expressions
  name := "member_access"
  body :=
    .alt [
      .seq [
        .alt [
          .term ⟨.word "require", false⟩,
          .term ⟨.word "require_exact", false⟩,
          .term ⟨.word "require_stripped", false⟩
        ],
        .term ⟨.tag .lParen, false⟩,
        .star (
          .term ⟨.tag .newline, false⟩),
        .opt (
          .rule "type_expr"),
        .star (
          .term ⟨.tag .newline, false⟩),
        .term ⟨.tag .rParen, false⟩
      ],
      .term ⟨.member, false⟩
    ]

def «index» : Rule where
  section_ := .expressions
  name := "index"
  body :=
    .alt [
      .seq [
        .seq [
          .term ⟨.tag .dot, false⟩,
          .term ⟨.tag .dot, true⟩
        ],
        .opt (
          .rule "expression_item")
      ],
      .seq [
        .rule "expression_item",
        .opt (
          .seq [
            .seq [
              .term ⟨.tag .dot, false⟩,
              .term ⟨.tag .dot, true⟩
            ],
            .opt (
              .rule "expression_item")
          ])
      ]
    ]

def «call_arguments» : Rule where
  section_ := .expressions
  name := "call_arguments"
  body :=
    .list true false (
      .rule "argument")

def «argument» : Rule where
  section_ := .expressions
  name := "argument"
  body :=
    .alt [
      .seq [
        .seq [
          .term ⟨.tag .dot, false⟩,
          .term ⟨.tag .dot, true⟩,
          .term ⟨.tag .dot, true⟩
        ],
        .star (
          .term ⟨.tag .newline, false⟩),
        .rule "expression"
      ],
      .seq [
        .term ⟨.tag .at, false⟩,
        .rule "expression"
      ],
      .seq [
        .term ⟨.label, false⟩,
        .term ⟨.tag .colon, false⟩,
        .star (
          .term ⟨.tag .newline, false⟩),
        .rule "expression_item"
      ],
      .seq [
        .term ⟨.tag .ident, false⟩,
        .term ⟨.tag .colon, false⟩
      ],
      .rule "expression_item"
    ]

def «expression_item» : Rule where
  section_ := .expressions
  name := "expression_item"
  body :=
    .seq [
      .rule "expression",
      .opt (
        .seq [
          .term ⟨.tag .question, false⟩,
          .peek [[⟨.tag .newline, false⟩], [⟨.tag .semicolon, false⟩], [⟨.tag .comma, false⟩], [⟨.tag .rParen, false⟩], [⟨.tag .rBracket, false⟩], [⟨.tag .rBrace, false⟩]]
        ])
    ]

def «primary» : Rule where
  section_ := .expressions
  name := "primary"
  body :=
    .alt [
      .rule "literal",
      .seq [
        .not [[⟨.word "collect", false⟩, ⟨.tag .lBrace, false⟩]],
        .not [[⟨.word "codec", false⟩, ⟨.tag .dot, false⟩, ⟨.word "decode_as", false⟩, ⟨.tag .lParen, false⟩], [⟨.word "codec", false⟩, ⟨.tag .dot, false⟩, ⟨.word "read_as", false⟩, ⟨.tag .lParen, false⟩]],
        .notContextScope,
        .term ⟨.tag .ident, false⟩
      ],
      .rule "codec_schema_call",
      .rule "collect_expression",
      .rule "list_literal",
      .rule "record_literal",
      .rule "map_comprehension",
      .rule "block",
      .seq [
        .term ⟨.tag .lParen, false⟩,
        .term ⟨.tag .rParen, false⟩
      ],
      .seq [
        .term ⟨.tag .lParen, false⟩,
        .group (
          .seq [
            .star (
              .term ⟨.tag .newline, false⟩),
            .rule "expression_item",
            .star (
              .term ⟨.tag .newline, false⟩)
          ]),
        .term ⟨.tag .rParen, false⟩
      ],
      .rule "if_expression",
      .rule "match_expression",
      .seq [
        .term ⟨.keyword .«loop», false⟩,
        .rule "block"
      ],
      .seq [
        .term ⟨.keyword .«try», false⟩,
        .rule "block"
      ],
      .seq [
        .term ⟨.keyword .«try», false⟩,
        .rule "run_form",
        .not [[⟨.tag .question, false⟩]],
        .rule "run_end"
      ],
      .rule "retry_expression",
      .seq [
        .rule "run_form",
        .not [[⟨.tag .question, false⟩, ⟨.tag .lParen, false⟩], [⟨.tag .question, false⟩, ⟨.tag .lBracket, false⟩]],
        .alt [
          .seq [
            .term ⟨.tag .question, false⟩,
            .peek [[⟨.tag .pipeGt, false⟩]]
          ],
          .rule "run_end"
        ]
      ],
      .seq [
        .term ⟨.keyword .«spawn», false⟩,
        .alt [
          .seq [
            .rule "run_form",
            .not [[⟨.tag .question, false⟩, ⟨.tag .lParen, false⟩, ⟨.tag .rParen, false⟩], [⟨.tag .question, false⟩, ⟨.tag .lBracket, false⟩]],
            .rule "run_end"
          ],
          .seq [
            .not [[⟨.keyword .«run», false⟩], [⟨.tag .dot, true⟩], [⟨.tag .lBracket, true⟩]],
            .rule "operand"
          ]
        ]
      ],
      .seq [
        .term ⟨.keyword .«wait», false⟩,
        .rule "operand"
      ],
      .seq [
        .term ⟨.word "ctx", false⟩,
        .line (
          .rule "condition_expression"),
        .rule "block"
      ],
      .rule "context_scope",
      .rule "tempdir_scope",
      .rule "within_scope",
      .rule "resource_scope",
      .rule "item_expression",
      .rule "contextual_name_use"
    ]

/-- A keyword that is also a name (`CONTEXTUAL_NAMES`). -/
def «contextual_name» : Rule where
  section_ := .expressions
  name := "contextual_name"
  body :=
    .alt [
      .term ⟨.keyword .«run», false⟩,
      .term ⟨.keyword .«stream», false⟩,
      .term ⟨.keyword .«type», false⟩,
      .term ⟨.keyword .«match», false⟩,
      .term ⟨.keyword .«retry», false⟩,
      .term ⟨.keyword .«loop», false⟩,
      .term ⟨.keyword .«spawn», false⟩
    ]

/-- A binding, parameter or block parameter name: an identifier or a contextual name. -/
def «binding_name» : Rule where
  section_ := .expressions
  name := "binding_name"
  body :=
    .alt [
      .term ⟨.tag .ident, false⟩,
      .rule "contextual_name"
    ]

/-- A contextual name read as a value: the token after it cannot continue the form its keyword begins (`contextual_name_follows`). -/
def «contextual_name_use» : Rule where
  section_ := .expressions
  name := "contextual_name_use"
  body :=
    .alt [
      .seq [
        .not [[⟨.keyword .«run», false⟩, ⟨.tag .dot, true⟩, ⟨.word "status", true⟩], [⟨.keyword .«run», false⟩, ⟨.tag .dot, true⟩, ⟨.word "text", true⟩], [⟨.keyword .«run», false⟩, ⟨.tag .dot, true⟩, ⟨.word "bytes", true⟩], [⟨.keyword .«run», false⟩, ⟨.tag .dot, true⟩, ⟨.word "capture", true⟩], [⟨.keyword .«run», false⟩, ⟨.tag .dot, true⟩, ⟨.keyword .«stream», true⟩], [⟨.keyword .«run», false⟩, ⟨.tag .dot, true⟩, ⟨.word "builtin", true⟩]],
        .term ⟨.keyword .«run», false⟩,
        .peek [[⟨.tag .rParen, false⟩], [⟨.tag .rBracket, false⟩], [⟨.tag .rBrace, false⟩], [⟨.tag .comma, false⟩], [⟨.tag .semicolon, false⟩], [⟨.tag .newline, false⟩], [⟨.tag .eqEq, false⟩], [⟨.tag .bangEq, false⟩], [⟨.tag .questionQuestion, false⟩], [⟨.tag .question, false⟩], [⟨.tag .pipeGt, false⟩], [⟨.tag .plus, false⟩], [⟨.tag .star, false⟩], [⟨.tag .percent, false⟩], [⟨.tag .lt, false⟩], [⟨.tag .gt, false⟩], [⟨.tag .le, false⟩], [⟨.tag .ge, false⟩], [⟨.keyword .«and», false⟩], [⟨.keyword .«or», false⟩], [⟨.tag .dot, true⟩]]
      ],
      .seq [
        .term ⟨.keyword .«retry», false⟩,
        .peek [[⟨.tag .rParen, false⟩], [⟨.tag .rBracket, false⟩], [⟨.tag .rBrace, false⟩], [⟨.tag .comma, false⟩], [⟨.tag .semicolon, false⟩], [⟨.tag .newline, false⟩], [⟨.tag .eqEq, false⟩], [⟨.tag .bangEq, false⟩], [⟨.tag .questionQuestion, false⟩], [⟨.tag .question, false⟩], [⟨.tag .pipeGt, false⟩], [⟨.tag .plus, false⟩], [⟨.tag .star, false⟩], [⟨.tag .percent, false⟩], [⟨.tag .lt, false⟩], [⟨.tag .gt, false⟩], [⟨.tag .le, false⟩], [⟨.tag .ge, false⟩], [⟨.keyword .«and», false⟩], [⟨.keyword .«or», false⟩], [⟨.tag .dot, true⟩]]
      ],
      .seq [
        .alt [
          .term ⟨.keyword .«stream», false⟩,
          .term ⟨.keyword .«type», false⟩,
          .term ⟨.keyword .«match», false⟩,
          .term ⟨.keyword .«loop», false⟩,
          .term ⟨.keyword .«spawn», false⟩
        ],
        .peek [[⟨.tag .rParen, false⟩], [⟨.tag .rBracket, false⟩], [⟨.tag .rBrace, false⟩], [⟨.tag .comma, false⟩], [⟨.tag .semicolon, false⟩], [⟨.tag .newline, false⟩], [⟨.tag .eqEq, false⟩], [⟨.tag .bangEq, false⟩], [⟨.tag .questionQuestion, false⟩], [⟨.tag .question, false⟩], [⟨.tag .pipeGt, false⟩], [⟨.tag .plus, false⟩], [⟨.tag .star, false⟩], [⟨.tag .percent, false⟩], [⟨.tag .lt, false⟩], [⟨.tag .gt, false⟩], [⟨.tag .le, false⟩], [⟨.tag .ge, false⟩], [⟨.keyword .«and», false⟩], [⟨.keyword .«or», false⟩], [⟨.tag .dot, true⟩], [⟨.tag .lBracket, true⟩]]
      ]
    ]

def «codec_schema_call» : Rule where
  section_ := .expressions
  name := "codec_schema_call"
  body :=
    .alt [
      .seq [
        .term ⟨.word "codec", false⟩,
        .term ⟨.tag .dot, false⟩,
        .term ⟨.word "decode_as", false⟩,
        .term ⟨.tag .lParen, false⟩,
        .group (
          .seq [
            .seq [
              .star (
                .term ⟨.tag .newline, false⟩),
              .not [[⟨.tag .at, false⟩], [⟨.tag .dot, false⟩]],
              .opt (
                .seq [
                  .term ⟨.word "format", false⟩,
                  .term ⟨.tag .colon, false⟩,
                  .star (
                    .term ⟨.tag .newline, false⟩)
                ]),
              .rule "expression_item",
              .term ⟨.tag .comma, false⟩
            ],
            .seq [
              .star (
                .term ⟨.tag .newline, false⟩),
              .not [[⟨.tag .at, false⟩], [⟨.tag .dot, false⟩]],
              .opt (
                .seq [
                  .term ⟨.word "text", false⟩,
                  .term ⟨.tag .colon, false⟩,
                  .star (
                    .term ⟨.tag .newline, false⟩)
                ]),
              .rule "expression_item",
              .term ⟨.tag .comma, false⟩
            ],
            .star (
              .term ⟨.tag .newline, false⟩),
            .rule "type_expr",
            .star (
              .term ⟨.tag .newline, false⟩)
          ]),
        .term ⟨.tag .rParen, false⟩
      ],
      .seq [
        .term ⟨.word "codec", false⟩,
        .term ⟨.tag .dot, false⟩,
        .term ⟨.word "read_as", false⟩,
        .term ⟨.tag .lParen, false⟩,
        .group (
          .seq [
            .seq [
              .star (
                .term ⟨.tag .newline, false⟩),
              .not [[⟨.tag .at, false⟩], [⟨.tag .dot, false⟩]],
              .opt (
                .seq [
                  .term ⟨.word "format", false⟩,
                  .term ⟨.tag .colon, false⟩,
                  .star (
                    .term ⟨.tag .newline, false⟩)
                ]),
              .rule "expression_item",
              .term ⟨.tag .comma, false⟩
            ],
            .seq [
              .star (
                .term ⟨.tag .newline, false⟩),
              .not [[⟨.tag .at, false⟩], [⟨.tag .dot, false⟩]],
              .opt (
                .seq [
                  .term ⟨.word "path", false⟩,
                  .term ⟨.tag .colon, false⟩,
                  .star (
                    .term ⟨.tag .newline, false⟩)
                ]),
              .rule "expression_item",
              .term ⟨.tag .comma, false⟩
            ],
            .star (
              .term ⟨.tag .newline, false⟩),
            .rule "type_expr",
            .star (
              .term ⟨.tag .newline, false⟩)
          ]),
        .term ⟨.tag .rParen, false⟩
      ]
    ]

def «literal» : Rule where
  section_ := .expressions
  name := "literal"
  body :=
    .alt [
      .term ⟨.keyword .«null», false⟩,
      .term ⟨.keyword .«true», false⟩,
      .term ⟨.keyword .«false», false⟩,
      .term ⟨.tag .int, false⟩,
      .term ⟨.tag .float, false⟩,
      .term ⟨.tag .duration, false⟩,
      .term ⟨.tag .string, false⟩,
      .term ⟨.tag .fmtString, false⟩,
      .term ⟨.tag .regex, false⟩,
      .term ⟨.tag .bytes, false⟩,
      .term ⟨.tag .pathString, false⟩,
      .term ⟨.tag .pathFmtString, false⟩,
      .term ⟨.tag .globString, false⟩,
      .term ⟨.tag .envString, false⟩
    ]

def «list_literal» : Rule where
  section_ := .expressions
  name := "list_literal"
  body :=
    .alt [
      .seq [
        .term ⟨.tag .lBracket, false⟩,
        .list true false (
          .seq [
            .opt (
              .seq [
                .term ⟨.tag .at, false⟩,
                .star (
                  .term ⟨.tag .newline, false⟩)
              ]),
            .rule "expression_item"
          ]),
        .term ⟨.tag .rBracket, false⟩
      ],
      .seq [
        .term ⟨.tag .lBracket, false⟩,
        .star (
          .term ⟨.tag .newline, false⟩),
        .rule "expression",
        .star (
          .term ⟨.tag .newline, false⟩),
        .rule "comprehension",
        .term ⟨.tag .rBracket, false⟩
      ]
    ]

def «comprehension» : Rule where
  section_ := .expressions
  name := "comprehension"
  body :=
    .seq [
      .term ⟨.keyword .«for», false⟩,
      .rule "loop_target",
      .term ⟨.keyword .«in», false⟩,
      .rule "expression",
      .star (
        .seq [
          .star (
            .term ⟨.tag .newline, false⟩),
          .alt [
            .seq [
              .term ⟨.keyword .«for», false⟩,
              .rule "loop_target",
              .term ⟨.keyword .«in», false⟩,
              .rule "expression"
            ],
            .seq [
              .term ⟨.keyword .«if», false⟩,
              .rule "expression"
            ]
          ]
        ]),
      .star (
        .term ⟨.tag .newline, false⟩)
    ]

def «record_literal» : Rule where
  section_ := .expressions
  name := "record_literal"
  body :=
    .seq [
      .term ⟨.tag .lBrace, false⟩,
      .list true false (
        .rule "record_field"),
      .term ⟨.tag .rBrace, false⟩
    ]

def «record_field» : Rule where
  section_ := .expressions
  name := "record_field"
  body :=
    .alt [
      .seq [
        .seq [
          .term ⟨.tag .dot, false⟩,
          .term ⟨.tag .dot, true⟩,
          .term ⟨.tag .dot, true⟩
        ],
        .rule "expression"
      ],
      .seq [
        .term ⟨.tag .lBracket, false⟩,
        .star (
          .term ⟨.tag .newline, false⟩),
        .rule "expression",
        .star (
          .term ⟨.tag .newline, false⟩),
        .term ⟨.tag .rBracket, false⟩,
        .term ⟨.tag .colon, false⟩,
        .rule "expression_item"
      ],
      .seq [
        .alt [
          .term ⟨.label, false⟩,
          .term ⟨.quotedKey, false⟩
        ],
        .star (
          .seq [
            .term ⟨.tag .dot, false⟩,
            .term ⟨.label, false⟩
          ]),
        .term ⟨.tag .colon, false⟩,
        .rule "expression_item"
      ],
      .term ⟨.tag .ident, false⟩
    ]

def «map_comprehension» : Rule where
  section_ := .expressions
  name := "map_comprehension"
  body :=
    .seq [
      .term ⟨.tag .lBrace, false⟩,
      .star (
        .term ⟨.tag .newline, false⟩),
      .alt [
        .seq [
          .term ⟨.tag .lBracket, false⟩,
          .star (
            .term ⟨.tag .newline, false⟩),
          .rule "expression",
          .star (
            .term ⟨.tag .newline, false⟩),
          .term ⟨.tag .rBracket, false⟩
        ],
        .seq [
          .alt [
            .term ⟨.label, false⟩,
            .term ⟨.tag .string, false⟩
          ],
          .star (
            .seq [
              .term ⟨.tag .dot, false⟩,
              .term ⟨.label, false⟩
            ])
        ]
      ],
      .term ⟨.tag .colon, false⟩,
      .rule "expression",
      .star (
        .term ⟨.tag .newline, false⟩),
      .rule "comprehension",
      .term ⟨.tag .rBrace, false⟩
    ]

def «if_expression» : Rule where
  section_ := .expressions
  name := "if_expression"
  body :=
    .seq [
      .term ⟨.keyword .«if», false⟩,
      .rule "condition",
      .rule "block",
      .star (
        .seq [
          .star (
            .term ⟨.tag .newline, false⟩),
          .term ⟨.keyword .«else», false⟩,
          .term ⟨.keyword .«if», false⟩,
          .rule "condition",
          .rule "block"
        ]),
      .star (
        .term ⟨.tag .newline, false⟩),
      .term ⟨.keyword .«else», false⟩,
      .rule "block"
    ]

def «match_expression» : Rule where
  section_ := .expressions
  name := "match_expression"
  body :=
    .seq [
      .term ⟨.keyword .«match», false⟩,
      .not [[⟨.tag .dot, true⟩], [⟨.tag .lBracket, true⟩]],
      .rule "condition_expression",
      .term ⟨.tag .lBrace, false⟩,
      .star (
        .alt [
          .rule "separator",
          .seq [
            .rule "match_expression_arm",
            .alt [
              .term ⟨.tag .comma, false⟩,
              .rule "separator"
            ]
          ]
        ]),
      .opt (
        .alt [
          .rule "match_expression_arm",
          .seq [
            .rule "else_arm_head",
            .rule "arm_value",
            .opt (
              .term ⟨.tag .comma, false⟩),
            .star (
              .rule "separator")
          ]
        ]),
      .term ⟨.tag .rBrace, false⟩
    ]

def «match_expression_arm» : Rule where
  section_ := .expressions
  name := "match_expression_arm"
  body :=
    .seq [
      .rule "arm_head",
      .rule "arm_value"
    ]

def «arm_value» : Rule where
  section_ := .expressions
  name := "arm_value"
  body :=
    .alt [
      .rule "block",
      .seq [
        .not [[⟨.tag .lBrace, false⟩]],
        .rule "expression_item"
      ],
      .seq [
        .rule "record_expression",
        .opt (
          .term ⟨.tag .question, false⟩)
      ]
    ]

def «record_expression» : Rule where
  section_ := .expressions
  name := "record_expression"
  body :=
    .seq [
      .alt [
        .rule "record_literal",
        .rule "map_comprehension"
      ],
      .star (
        .rule "postfix"),
      .rule "logical_tail",
      .star (
        .seq [
          .term ⟨.tag .pipeGt, false⟩,
          .rule "pipe_stage"
        ])
    ]

def «retry_expression» : Rule where
  section_ := .expressions
  name := "retry_expression"
  body :=
    .seq [
      .term ⟨.keyword .«retry», false⟩,
      .alt [
        .seq [
          .term ⟨.tag .lBracket, false⟩,
          .list true false (
            .rule "expression"),
          .term ⟨.tag .rBracket, false⟩
        ],
        .seq [
          .term ⟨.keyword .«backoff», false⟩,
          .rule "backoff_range",
          .term ⟨.keyword .«within», false⟩,
          .rule "head_duration"
        ]
      ],
      .opt (
        .seq [
          .term ⟨.word "on", false⟩,
          .term ⟨.tag .lParen, false⟩,
          .star (
            .term ⟨.tag .newline, false⟩),
          .rule "pattern",
          .star (
            .term ⟨.tag .newline, false⟩),
          .term ⟨.tag .rParen, false⟩,
          .star (
            .seq [
              .term ⟨.word "as", false⟩,
              .term ⟨.tag .ident, false⟩
            ])
        ]),
      .rule "block"
    ]

def «operand» : Rule where
  section_ := .expressions
  name := "operand"
  body :=
    .seq [
      .alt [
        .seq [
          .alt [
            .term ⟨.tag .bang, false⟩,
            .term ⟨.tag .minus, false⟩
          ],
          .rule "unary"
        ],
        .seq [
          .rule "primary",
          .star (
            .alt [
              .seq [
                .term ⟨.tag .dot, true⟩,
                .term ⟨.member, false⟩
              ],
              .seq [
                .term ⟨.tag .lBracket, true⟩,
                .rule "index",
                .term ⟨.tag .rBracket, false⟩
              ],
              .seq [
                .term ⟨.tag .lParen, true⟩,
                .rule "call_arguments",
                .term ⟨.tag .rParen, false⟩
              ]
            ])
        ]
      ],
      .not [[⟨.tag .dot, false⟩, ⟨.member, false⟩], [⟨.tag .lBracket, false⟩], [⟨.tag .lParen, false⟩]]
    ]

def «context_scope» : Rule where
  section_ := .expressions
  name := "context_scope"
  body :=
    .seq [
      .alt [
        .term ⟨.word "cd", false⟩,
        .term ⟨.word "env", false⟩
      ],
      .term ⟨.tag .lParen, false⟩,
      .rule "expression",
      .term ⟨.tag .rParen, false⟩,
      .star (
        .term ⟨.tag .newline, false⟩),
      .rule "block"
    ]

def «within_scope» : Rule where
  section_ := .expressions
  name := "within_scope"
  body :=
    .seq [
      .term ⟨.keyword .«within», false⟩,
      .alt [
        .term ⟨.tag .duration, false⟩,
        .seq [
          .term ⟨.tag .ident, false⟩,
          .star (
            .seq [
              .term ⟨.tag .dot, false⟩,
              .term ⟨.tag .ident, false⟩
            ])
        ]
      ],
      .rule "block"
    ]

def «collect_expression» : Rule where
  section_ := .expressions
  name := "collect_expression"
  body :=
    .seq [
      .term ⟨.word "collect", false⟩,
      .rule "block"
    ]

def «head_duration» : Rule where
  section_ := .expressions
  name := "head_duration"
  body :=
    .alt [
      .term ⟨.tag .duration, false⟩,
      .seq [
        .term ⟨.tag .ident, false⟩,
        .star (
          .seq [
            .term ⟨.tag .dot, false⟩,
            .term ⟨.tag .ident, false⟩
          ])
      ]
    ]

def «backoff_range» : Rule where
  section_ := .expressions
  name := "backoff_range"
  body :=
    .seq [
      .rule "head_duration",
      .term ⟨.tag .dot, false⟩,
      .term ⟨.tag .dot, true⟩,
      .rule "head_duration"
    ]

def «tempdir_scope» : Rule where
  section_ := .expressions
  name := "tempdir_scope"
  body :=
    .seq [
      .term ⟨.word "tempdir", false⟩,
      .term ⟨.tag .ident, false⟩,
      .opt (
        .seq [
          .term ⟨.word "at", false⟩,
          .rule "condition_expression"
        ]),
      .term ⟨.tag .lBrace, false⟩,
      .star (
        .rule "separator"),
      .rule "statements",
      .term ⟨.tag .rBrace, false⟩
    ]

def «resource_scope» : Rule where
  section_ := .expressions
  name := "resource_scope"
  body :=
    .seq [
      .term ⟨.keyword .«with», false⟩,
      .list true true (
        .seq [
          .term ⟨.tag .ident, false⟩,
          .term ⟨.tag .equals, false⟩,
          .rule "condition_expression"
        ]),
      .rule "block"
    ]

def «item_expression» : Rule where
  section_ := .expressions
  name := "item_expression"
  body :=
    .seq [
      .term ⟨.tag .dot, false⟩,
      .alt [
        .term ⟨.member, false⟩,
        .not [[⟨.member, false⟩], [⟨.tag .dot, false⟩]]
      ]
    ]

def «multiplicative_tail» : Rule where
  section_ := .expressions
  name := "multiplicative_tail"
  body :=
    .seq [
      .rule "conversion_tail",
      .star (
        .seq [
          .alt [
            .term ⟨.tag .star, false⟩,
            .term ⟨.tag .slash, false⟩,
            .term ⟨.tag .percent, false⟩,
            .term ⟨.tag .amp, false⟩
          ],
          .star (
            .term ⟨.tag .newline, false⟩),
          .rule "conversion"
        ])
    ]

def «additive_tail» : Rule where
  section_ := .expressions
  name := "additive_tail"
  body :=
    .seq [
      .rule "multiplicative_tail",
      .star (
        .seq [
          .alt [
            .term ⟨.tag .plus, false⟩,
            .term ⟨.tag .minus, false⟩,
            .term ⟨.tag .pipe, false⟩
          ],
          .star (
            .term ⟨.tag .newline, false⟩),
          .rule "multiplicative"
        ])
    ]

def «stage_end» : Rule where
  section_ := .expressions
  name := "stage_end"
  body :=
    .peek [[⟨.tag .newline, false⟩], [⟨.tag .semicolon, false⟩], [⟨.tag .rBrace, false⟩], [⟨.tag .pipeGt, false⟩], [⟨.tag .rParen, false⟩], [⟨.tag .rBracket, false⟩], [⟨.tag .comma, false⟩]]

def «condition_expression» : Rule where
  section_ := .expressions
  name := "condition_expression"
  body :=
    .seq [
      .rule "condition_logical",
      .star (
        .seq [
          .term ⟨.tag .pipeGt, false⟩,
          .rule "condition_pipe_stage"
        ])
    ]

def «condition_logical» : Rule where
  section_ := .expressions
  name := "condition_logical"
  body :=
    .seq [
      .rule "condition_conjunction",
      .star (
        .seq [
          .alt [
            .alt [
              .term ⟨.tag .questionQuestion, false⟩
            ],
            .term ⟨.keyword .«or», false⟩
          ],
          .star (
            .term ⟨.tag .newline, false⟩),
          .rule "condition_conjunction"
        ])
    ]

def «condition_conjunction» : Rule where
  section_ := .expressions
  name := "condition_conjunction"
  body :=
    .seq [
      .rule "condition_equality",
      .star (
        .seq [
          .term ⟨.keyword .«and», false⟩,
          .star (
            .term ⟨.tag .newline, false⟩),
          .rule "condition_equality"
        ])
    ]

def «condition_equality» : Rule where
  section_ := .expressions
  name := "condition_equality"
  body :=
    .alt [
      .rule "ordering",
      .seq [
        .rule "equality_operand",
        .star (
          .alt [
            .seq [
              .alt [
                .term ⟨.tag .eqEq, false⟩,
                .term ⟨.tag .bangEq, false⟩
              ],
              .star (
                .term ⟨.tag .newline, false⟩),
              .rule "equality_operand"
            ],
            .seq [
              .term ⟨.word "is", false⟩,
              .star (
                .term ⟨.tag .newline, false⟩),
              .rule "condition_test_pattern"
            ]
          ])
      ]
    ]

def «condition_pipe_stage» : Rule where
  section_ := .expressions
  name := "condition_pipe_stage"
  body :=
    .alt [
      .rule "condition_stream_stage",
      .rule "condition_value_stage"
    ]

def «condition_value_stage» : Rule where
  section_ := .expressions
  name := "condition_value_stage"
  body :=
    .seq [
      .not [[⟨.word "where", false⟩], [⟨.word "map", false⟩], [⟨.word "par-map", false⟩], [⟨.word "each", false⟩], [⟨.word "batch", false⟩], [⟨.word "sort", false⟩], [⟨.word "sort-by", false⟩], [⟨.word "take", false⟩], [⟨.word "drop", false⟩], [⟨.word "first", false⟩], [⟨.word "last", false⟩], [⟨.word "unique-by", false⟩], [⟨.word "enumerate", false⟩], [⟨.word "zip", false⟩], [⟨.word "range", false⟩], [⟨.word "repeat", false⟩], [⟨.word "tee", false⟩], [⟨.word "sum", false⟩], [⟨.word "min", false⟩], [⟨.word "max", false⟩], [⟨.word "group-by", false⟩], [⟨.word "fold", false⟩], [⟨.word "reduce", false⟩], [⟨.word "flat-map", false⟩], [⟨.word "any", false⟩], [⟨.word "all", false⟩], [⟨.word "shuffle", false⟩], [⟨.word "table", false⟩, ⟨.tag .dot, true⟩, ⟨.word "print", true⟩], [⟨.word "text", false⟩, ⟨.tag .dot, true⟩, ⟨.word "lines", true⟩], [⟨.word "bytes", false⟩, ⟨.tag .dot, true⟩, ⟨.word "chunks", true⟩], [⟨.word "json", false⟩, ⟨.tag .dot, true⟩, ⟨.word "lines", true⟩], [⟨.word "json", false⟩, ⟨.tag .dot, true⟩, ⟨.keyword .«stream», true⟩], [⟨.word "count", false⟩], [⟨.word "collect", false⟩], [⟨.word "reduce-by", false⟩]],
      .rule "condition_stage_expression"
    ]

def «condition_stage_expression» : Rule where
  section_ := .expressions
  name := "condition_stage_expression"
  body :=
    .rule "condition_logical"

def «condition_stream_stage» : Rule where
  section_ := .expressions
  name := "condition_stream_stage"
  body :=
    .alt [
      .seq [
        .alt [
          .term ⟨.word "where", false⟩,
          .term ⟨.word "map", false⟩,
          .term ⟨.word "par-map", false⟩,
          .term ⟨.word "each", false⟩,
          .term ⟨.word "sort-by", false⟩,
          .term ⟨.word "unique-by", false⟩,
          .term ⟨.word "tee", false⟩,
          .term ⟨.word "group-by", false⟩,
          .term ⟨.word "flat-map", false⟩,
          .term ⟨.word "any", false⟩,
          .term ⟨.word "all", false⟩
        ],
        .alt [
          .seq [
            .seq [
              .term ⟨.tag .lParen, false⟩,
              .star (
                .term ⟨.tag .newline, false⟩),
              .term ⟨.tag .rParen, false⟩
            ],
            .alt [
              .seq [
                .not [[⟨.tag .lBrace, false⟩]],
                .rule "condition_stage_expression"
              ],
              .rule "stage_end",
              .peek [[⟨.tag .lBrace, false⟩]]
            ]
          ],
          .seq [
            .alt [
              .seq [
                .term ⟨.tag .lParen, false⟩,
                .star (
                  .term ⟨.tag .newline, false⟩),
                .not [[⟨.tag .rParen, false⟩], [⟨.tag .newline, false⟩]],
                .rule "call_arguments",
                .term ⟨.tag .rParen, false⟩
              ],
              .not [[⟨.tag .lParen, false⟩]]
            ],
            .alt [
              .seq [
                .rule "block",
                .seq [
                  .star (
                    .rule "postfix"),
                  .rule "condition_logical_tail"
                ]
              ],
              .seq [
                .not [[⟨.tag .lBrace, false⟩]],
                .rule "condition_stage_expression"
              ],
              .rule "stage_end"
            ]
          ]
        ]
      ],
      .seq [
        .alt [
          .term ⟨.word "batch", false⟩,
          .term ⟨.word "fold", false⟩,
          .term ⟨.word "reduce", false⟩,
          .term ⟨.word "count", false⟩,
          .term ⟨.word "collect", false⟩,
          .term ⟨.word "reduce-by", false⟩
        ],
        .alt [
          .seq [
            .seq [
              .term ⟨.tag .lParen, false⟩,
              .star (
                .term ⟨.tag .newline, false⟩),
              .term ⟨.tag .rParen, false⟩
            ],
            .seq [
              .star (
                .rule "postfix"),
              .rule "condition_logical_tail"
            ]
          ],
          .seq [
            .alt [
              .seq [
                .term ⟨.tag .lParen, false⟩,
                .star (
                  .term ⟨.tag .newline, false⟩),
                .not [[⟨.tag .rParen, false⟩], [⟨.tag .newline, false⟩]],
                .rule "call_arguments",
                .term ⟨.tag .rParen, false⟩
              ],
              .not [[⟨.tag .lParen, false⟩]]
            ],
            .alt [
              .seq [
                .rule "block",
                .seq [
                  .star (
                    .rule "postfix"),
                  .rule "condition_logical_tail"
                ]
              ],
              .seq [
                .not [[⟨.tag .lBrace, false⟩]],
                .seq [
                  .star (
                    .rule "postfix"),
                  .rule "condition_logical_tail"
                ]
              ]
            ]
          ]
        ]
      ],
      .seq [
        .alt [
          .term ⟨.word "sort", false⟩,
          .term ⟨.word "take", false⟩,
          .term ⟨.word "drop", false⟩,
          .term ⟨.word "first", false⟩,
          .term ⟨.word "last", false⟩,
          .term ⟨.word "enumerate", false⟩,
          .term ⟨.word "zip", false⟩,
          .term ⟨.word "range", false⟩,
          .term ⟨.word "repeat", false⟩,
          .term ⟨.word "sum", false⟩,
          .term ⟨.word "min", false⟩,
          .term ⟨.word "max", false⟩,
          .term ⟨.word "shuffle", false⟩,
          .seq [
            .term ⟨.word "table", false⟩,
            .term ⟨.tag .dot, true⟩,
            .term ⟨.word "print", true⟩
          ],
          .seq [
            .term ⟨.word "text", false⟩,
            .term ⟨.tag .dot, true⟩,
            .term ⟨.word "lines", true⟩
          ],
          .seq [
            .term ⟨.word "bytes", false⟩,
            .term ⟨.tag .dot, true⟩,
            .term ⟨.word "chunks", true⟩
          ],
          .seq [
            .term ⟨.word "json", false⟩,
            .term ⟨.tag .dot, true⟩,
            .term ⟨.word "lines", true⟩
          ],
          .seq [
            .term ⟨.word "json", false⟩,
            .term ⟨.tag .dot, true⟩,
            .term ⟨.keyword .«stream», true⟩
          ]
        ],
        .alt [
          .seq [
            .term ⟨.tag .lParen, false⟩,
            .rule "call_arguments",
            .term ⟨.tag .rParen, false⟩
          ],
          .not [[⟨.tag .lParen, false⟩]]
        ],
        .seq [
          .star (
            .rule "postfix"),
          .rule "condition_logical_tail"
        ]
      ]
    ]

def «condition_equality_tail» : Rule where
  section_ := .expressions
  name := "condition_equality_tail"
  body :=
    .alt [
      .seq [
        .rule "additive_tail",
        .alt [
          .term ⟨.tag .lt, false⟩,
          .term ⟨.tag .le, false⟩,
          .term ⟨.tag .gt, false⟩,
          .term ⟨.tag .ge, false⟩
        ],
        .star (
          .term ⟨.tag .newline, false⟩),
        .rule "additive"
      ],
      .seq [
        .rule "additive_tail",
        .star (
          .seq [
            .alt [
              .term ⟨.keyword .«in», false⟩,
              .seq [
                .term ⟨.keyword .«not», false⟩,
                .term ⟨.keyword .«in», false⟩
              ]
            ],
            .star (
              .term ⟨.tag .newline, false⟩),
            .rule "additive"
          ]),
        .star (
          .alt [
            .seq [
              .alt [
                .term ⟨.tag .eqEq, false⟩,
                .term ⟨.tag .bangEq, false⟩
              ],
              .star (
                .term ⟨.tag .newline, false⟩),
              .rule "equality_operand"
            ],
            .seq [
              .term ⟨.word "is", false⟩,
              .star (
                .term ⟨.tag .newline, false⟩),
              .rule "condition_test_pattern"
            ]
          ])
      ]
    ]

def «condition_conjunction_tail» : Rule where
  section_ := .expressions
  name := "condition_conjunction_tail"
  body :=
    .seq [
      .rule "condition_equality_tail",
      .star (
        .seq [
          .term ⟨.keyword .«and», false⟩,
          .star (
            .term ⟨.tag .newline, false⟩),
          .rule "condition_equality"
        ])
    ]

def «condition_logical_tail» : Rule where
  section_ := .expressions
  name := "condition_logical_tail"
  body :=
    .seq [
      .rule "condition_conjunction_tail",
      .star (
        .seq [
          .alt [
            .alt [
              .term ⟨.tag .questionQuestion, false⟩
            ],
            .term ⟨.keyword .«or», false⟩
          ],
          .star (
            .term ⟨.tag .newline, false⟩),
          .rule "condition_conjunction"
        ])
    ]

def «test_pattern» : Rule where
  section_ := .patterns
  name := "test_pattern"
  body :=
    .alt [
      .seq [
        .rule "builtin_type",
        .opt (
          .rule "type_arguments"),
        .opt (
          .term ⟨.tag .question, false⟩)
      ],
      .seq [
        .rule "angle_builtin_type",
        .opt (
          .term ⟨.tag .question, false⟩)
      ],
      .seq [
        .rule "named_type",
        .alt [
          .seq [
            .rule "type_arguments",
            .opt (
              .term ⟨.tag .question, false⟩)
          ],
          .term ⟨.tag .question, false⟩
        ]
      ],
      .seq [
        .alt [
          .seq [
            .alt [
              .term ⟨.word "_", false⟩,
              .seq [
                .not [[⟨.word "is", false⟩]],
                .term ⟨.name, false⟩
              ]
            ],
            .term ⟨.word "is", false⟩,
            .rule "type_expr"
          ],
          .rule "primary_pattern"
        ],
        .star (
          .seq [
            .term ⟨.word "as", false⟩,
            .not [[⟨.word "_", false⟩]],
            .term ⟨.tag .ident, false⟩
          ])
      ]
    ]

def «pattern» : Rule where
  section_ := .patterns
  name := "pattern"
  body :=
    .seq [
      .rule "alias_pattern",
      .star (
        .seq [
          .term ⟨.tag .pipe, false⟩,
          .star (
            .term ⟨.tag .newline, false⟩),
          .rule "alias_pattern"
        ])
    ]

def «alias_pattern» : Rule where
  section_ := .patterns
  name := "alias_pattern"
  body :=
    .seq [
      .rule "typed_pattern",
      .star (
        .seq [
          .term ⟨.word "as", false⟩,
          .not [[⟨.word "_", false⟩]],
          .term ⟨.tag .ident, false⟩
        ])
    ]

def «typed_pattern» : Rule where
  section_ := .patterns
  name := "typed_pattern"
  body :=
    .alt [
      .seq [
        .alt [
          .term ⟨.word "_", false⟩,
          .seq [
            .not [[⟨.word "is", false⟩]],
            .term ⟨.name, false⟩
          ]
        ],
        .term ⟨.word "is", false⟩,
        .rule "type_expr"
      ],
      .rule "primary_pattern"
    ]

def «primary_pattern» : Rule where
  section_ := .patterns
  name := "primary_pattern"
  body :=
    .alt [
      .seq [
        .term ⟨.tag .lParen, false⟩,
        .star (
          .term ⟨.tag .newline, false⟩),
        .rule "pattern",
        .star (
          .term ⟨.tag .newline, false⟩),
        .term ⟨.tag .rParen, false⟩
      ],
      .seq [
        .term ⟨.word "_", false⟩,
        .not [[⟨.word "is", false⟩]]
      ],
      .seq [
        .term ⟨.word "is", false⟩,
        .term ⟨.tag .ident, false⟩,
        .opt (
          .seq [
            .term ⟨.tag .dot, false⟩,
            .term ⟨.tag .ident, false⟩
          ])
      ],
      .seq [
        .term ⟨.name, false⟩,
        .seq [
          .term ⟨.tag .dot, false⟩,
          .term ⟨.tag .ident, false⟩
        ],
        .term ⟨.tag .lParen, false⟩,
        .opt (
          .rule "pattern"),
        .term ⟨.tag .rParen, false⟩
      ],
      .seq [
        .term ⟨.name, false⟩,
        .seq [
          .term ⟨.tag .dot, false⟩,
          .term ⟨.tag .ident, false⟩
        ],
        .opt (
          .seq [
            .term ⟨.tag .dot, false⟩,
            .term ⟨.tag .ident, false⟩
          ]),
        .opt (
          .rule "record_pattern")
      ],
      .seq [
        .term ⟨.name, false⟩,
        .term ⟨.tag .lParen, false⟩,
        .opt (
          .seq [
            .rule "pattern",
            .star (
              .seq [
                .term ⟨.tag .comma, false⟩,
                .rule "pattern"
              ]),
            .opt (
              .term ⟨.tag .comma, false⟩)
          ]),
        .term ⟨.tag .rParen, false⟩
      ],
      .seq [
        .seq [
          .term ⟨.tag .dot, false⟩,
          .term ⟨.tag .ident, false⟩
        ],
        .term ⟨.tag .lParen, false⟩,
        .opt (
          .seq [
            .rule "pattern",
            .star (
              .seq [
                .term ⟨.tag .comma, false⟩,
                .rule "pattern"
              ]),
            .opt (
              .term ⟨.tag .comma, false⟩)
          ]),
        .term ⟨.tag .rParen, false⟩
      ],
      .seq [
        .term ⟨.tag .dot, false⟩,
        .term ⟨.tag .ident, false⟩,
        .opt (
          .rule "record_pattern")
      ],
      .seq [
        .not [[⟨.word "is", false⟩], [⟨.word "_", false⟩]],
        .term ⟨.name, false⟩,
        .not [[⟨.word "is", false⟩]]
      ],
      .seq [
        .rule "contextual_name",
        .not [[⟨.word "is", false⟩]]
      ],
      .term ⟨.keyword .«null», false⟩,
      .term ⟨.keyword .«true», false⟩,
      .term ⟨.keyword .«false», false⟩,
      .seq [
        .term ⟨.tag .minus, false⟩,
        .alt [
          .term ⟨.tag .int, true⟩,
          .term ⟨.tag .float, true⟩
        ]
      ],
      .term ⟨.tag .int, false⟩,
      .term ⟨.tag .float, false⟩,
      .term ⟨.tag .duration, false⟩,
      .term ⟨.tag .string, false⟩,
      .term ⟨.tag .bytes, false⟩,
      .term ⟨.tag .fmtString, false⟩,
      .rule "list_pattern",
      .rule "record_pattern"
    ]

def «list_pattern» : Rule where
  section_ := .patterns
  name := "list_pattern"
  body :=
    .seq [
      .term ⟨.tag .lBracket, false⟩,
      .star (
        .term ⟨.tag .newline, false⟩),
      .opt (
        .seq [
          .alt [
            .seq [
              .rule "pattern",
              .star (
                .seq [
                  .star (
                    .term ⟨.tag .newline, false⟩),
                  .term ⟨.tag .comma, false⟩,
                  .star (
                    .term ⟨.tag .newline, false⟩),
                  .rule "pattern"
                ]),
              .opt (
                .seq [
                  .star (
                    .term ⟨.tag .newline, false⟩),
                  .term ⟨.tag .comma, false⟩,
                  .star (
                    .term ⟨.tag .newline, false⟩),
                  .rule "list_rest"
                ])
            ],
            .rule "list_rest"
          ],
          .opt (
            .seq [
              .star (
                .term ⟨.tag .newline, false⟩),
              .term ⟨.tag .comma, false⟩
            ])
        ]),
      .star (
        .term ⟨.tag .newline, false⟩),
      .term ⟨.tag .rBracket, false⟩
    ]

def «list_rest» : Rule where
  section_ := .patterns
  name := "list_rest"
  body :=
    .seq [
      .seq [
        .term ⟨.tag .dot, false⟩,
        .term ⟨.tag .dot, true⟩
      ],
      .opt (
        .term ⟨.tag .ident, false⟩)
    ]

def «record_pattern» : Rule where
  section_ := .patterns
  name := "record_pattern"
  body :=
    .seq [
      .term ⟨.tag .lBrace, false⟩,
      .list true false (
        .rule "record_pattern_field"),
      .term ⟨.tag .rBrace, false⟩
    ]

def «record_pattern_field» : Rule where
  section_ := .patterns
  name := "record_pattern_field"
  body :=
    .alt [
      .seq [
        .term ⟨.tag .dot, false⟩,
        .term ⟨.tag .dot, true⟩
      ],
      .seq [
        .term ⟨.label, false⟩,
        .term ⟨.tag .colon, false⟩,
        .rule "pattern"
      ],
      .term ⟨.tag .ident, false⟩
    ]

def «condition_primary_pattern» : Rule where
  section_ := .patterns
  name := "condition_primary_pattern"
  body :=
    .alt [
      .seq [
        .term ⟨.tag .lParen, false⟩,
        .star (
          .term ⟨.tag .newline, false⟩),
        .rule "pattern",
        .star (
          .term ⟨.tag .newline, false⟩),
        .term ⟨.tag .rParen, false⟩
      ],
      .seq [
        .term ⟨.word "_", false⟩,
        .not [[⟨.word "is", false⟩]]
      ],
      .seq [
        .term ⟨.word "is", false⟩,
        .term ⟨.tag .ident, false⟩,
        .opt (
          .seq [
            .term ⟨.tag .dot, false⟩,
            .term ⟨.tag .ident, false⟩
          ])
      ],
      .seq [
        .term ⟨.name, false⟩,
        .seq [
          .term ⟨.tag .dot, false⟩,
          .term ⟨.tag .ident, false⟩
        ],
        .term ⟨.tag .lParen, false⟩,
        .opt (
          .rule "pattern"),
        .term ⟨.tag .rParen, false⟩
      ],
      .seq [
        .term ⟨.name, false⟩,
        .seq [
          .term ⟨.tag .dot, false⟩,
          .term ⟨.tag .ident, false⟩
        ],
        .opt (
          .seq [
            .term ⟨.tag .dot, false⟩,
            .term ⟨.tag .ident, false⟩
          ]),
        .opt (
          .rule "condition_payload")
      ],
      .seq [
        .term ⟨.name, false⟩,
        .term ⟨.tag .lParen, false⟩,
        .opt (
          .seq [
            .rule "pattern",
            .star (
              .seq [
                .term ⟨.tag .comma, false⟩,
                .rule "pattern"
              ]),
            .opt (
              .term ⟨.tag .comma, false⟩)
          ]),
        .term ⟨.tag .rParen, false⟩
      ],
      .seq [
        .seq [
          .term ⟨.tag .dot, false⟩,
          .term ⟨.tag .ident, false⟩
        ],
        .term ⟨.tag .lParen, false⟩,
        .opt (
          .seq [
            .rule "pattern",
            .star (
              .seq [
                .term ⟨.tag .comma, false⟩,
                .rule "pattern"
              ]),
            .opt (
              .term ⟨.tag .comma, false⟩)
          ]),
        .term ⟨.tag .rParen, false⟩
      ],
      .seq [
        .term ⟨.tag .dot, false⟩,
        .term ⟨.tag .ident, false⟩,
        .opt (
          .rule "condition_payload")
      ],
      .seq [
        .not [[⟨.word "is", false⟩], [⟨.word "_", false⟩]],
        .term ⟨.name, false⟩,
        .not [[⟨.word "is", false⟩]]
      ],
      .term ⟨.keyword .«null», false⟩,
      .term ⟨.keyword .«true», false⟩,
      .term ⟨.keyword .«false», false⟩,
      .seq [
        .term ⟨.tag .minus, false⟩,
        .alt [
          .term ⟨.tag .int, true⟩,
          .term ⟨.tag .float, true⟩
        ]
      ],
      .term ⟨.tag .int, false⟩,
      .term ⟨.tag .float, false⟩,
      .term ⟨.tag .duration, false⟩,
      .term ⟨.tag .string, false⟩,
      .term ⟨.tag .bytes, false⟩,
      .term ⟨.tag .fmtString, false⟩,
      .rule "list_pattern",
      .rule "record_pattern"
    ]

def «condition_payload» : Rule where
  section_ := .patterns
  name := "condition_payload"
  body :=
    .seq [
      .term ⟨.tag .lBrace, false⟩,
      .star (
        .term ⟨.tag .newline, false⟩),
      .alt [
        .seq [
          .term ⟨.tag .dot, false⟩,
          .term ⟨.tag .dot, true⟩
        ],
        .seq [
          .term ⟨.tag .ident, false⟩,
          .term ⟨.tag .colon, false⟩,
          .rule "pattern"
        ]
      ],
      .star (
        .seq [
          .star (
            .term ⟨.tag .newline, false⟩),
          .term ⟨.tag .comma, false⟩,
          .star (
            .term ⟨.tag .newline, false⟩),
          .rule "record_pattern_field"
        ]),
      .opt (
        .seq [
          .star (
            .term ⟨.tag .newline, false⟩),
          .term ⟨.tag .comma, false⟩
        ]),
      .star (
        .term ⟨.tag .newline, false⟩),
      .term ⟨.tag .rBrace, false⟩
    ]

def «condition_test_pattern» : Rule where
  section_ := .patterns
  name := "condition_test_pattern"
  body :=
    .alt [
      .seq [
        .rule "builtin_type",
        .opt (
          .rule "type_arguments"),
        .opt (
          .term ⟨.tag .question, false⟩)
      ],
      .seq [
        .rule "angle_builtin_type",
        .opt (
          .term ⟨.tag .question, false⟩)
      ],
      .seq [
        .rule "named_type",
        .alt [
          .seq [
            .rule "type_arguments",
            .opt (
              .term ⟨.tag .question, false⟩)
          ],
          .term ⟨.tag .question, false⟩
        ]
      ],
      .seq [
        .alt [
          .seq [
            .alt [
              .term ⟨.word "_", false⟩,
              .seq [
                .not [[⟨.word "is", false⟩]],
                .term ⟨.name, false⟩
              ]
            ],
            .term ⟨.word "is", false⟩,
            .rule "type_expr"
          ],
          .rule "condition_primary_pattern"
        ],
        .star (
          .seq [
            .term ⟨.word "as", false⟩,
            .not [[⟨.word "_", false⟩]],
            .term ⟨.tag .ident, false⟩
          ])
      ]
    ]

def «type_expr» : Rule where
  section_ := .types
  name := "type_expr"
  body :=
    .alt [
      .rule "callable_type",
      .seq [
        .alt [
          .rule "builtin_type",
          .rule "named_type"
        ],
        .opt (
          .rule "type_arguments"),
        .opt (
          .term ⟨.tag .question, false⟩)
      ],
      .seq [
        .alt [
          .rule "angle_builtin_type",
          .seq [
            .rule "named_type",
            .rule "angle_arguments"
          ]
        ],
        .opt (
          .term ⟨.tag .question, false⟩)
      ]
    ]

def «callable_type» : Rule where
  section_ := .types
  name := "callable_type"
  body :=
    .alt [
      .seq [
        .term ⟨.keyword .«proc», false⟩,
        .seq [
          .term ⟨.tag .lParen, false⟩,
          .rule "parameters",
          .term ⟨.tag .rParen, false⟩
        ],
        .opt (
          .rule "effects"),
        .seq [
          .term ⟨.tag .arrow, false⟩,
          .rule "type_expr"
        ]
      ],
      .seq [
        .term ⟨.keyword .«pure», false⟩,
        .seq [
          .term ⟨.tag .lParen, false⟩,
          .rule "parameters",
          .term ⟨.tag .rParen, false⟩
        ],
        .seq [
          .term ⟨.tag .arrow, false⟩,
          .rule "type_expr"
        ]
      ]
    ]

def «builtin_type» : Rule where
  section_ := .types
  name := "builtin_type"
  body :=
    .alt [
      .seq [
        .term ⟨.word "List", false⟩,
        .term ⟨.tag .lBracket, false⟩,
        .rule "type_expr",
        .term ⟨.tag .rBracket, false⟩
      ],
      .seq [
        .term ⟨.word "Map", false⟩,
        .term ⟨.tag .lBracket, false⟩,
        .rule "type_expr",
        .opt (
          .seq [
            .term ⟨.tag .comma, false⟩,
            .rule "type_expr"
          ]),
        .term ⟨.tag .rBracket, false⟩
      ],
      .seq [
        .term ⟨.word "Stream", false⟩,
        .term ⟨.tag .lBracket, false⟩,
        .rule "type_expr",
        .term ⟨.tag .rBracket, false⟩
      ],
      .seq [
        .term ⟨.word "Module", false⟩,
        .term ⟨.tag .lBracket, false⟩,
        .rule "type_expr",
        .term ⟨.tag .rBracket, false⟩
      ],
      .seq [
        .term ⟨.word "Result", false⟩,
        .term ⟨.tag .lBracket, false⟩,
        .rule "type_expr",
        .opt (
          .seq [
            .term ⟨.tag .comma, false⟩,
            .rule "type_expr"
          ]),
        .term ⟨.tag .rBracket, false⟩
      ],
      .seq [
        .term ⟨.word "Union", false⟩,
        .term ⟨.tag .lBracket, false⟩,
        .rule "type_expr",
        .star (
          .seq [
            .term ⟨.tag .comma, false⟩,
            .rule "type_expr"
          ]),
        .term ⟨.tag .rBracket, false⟩
      ],
      .seq [
        .term ⟨.word "NonEmpty", false⟩,
        .term ⟨.tag .lBracket, false⟩,
        .rule "type_expr",
        .term ⟨.tag .rBracket, false⟩
      ],
      .seq [
        .term ⟨.word "Set", false⟩,
        .term ⟨.tag .lBracket, false⟩,
        .rule "type_expr",
        .term ⟨.tag .rBracket, false⟩
      ]
    ]

def «named_type» : Rule where
  section_ := .types
  name := "named_type"
  body :=
    .seq [
      .not [[⟨.word "List", false⟩], [⟨.word "Map", false⟩], [⟨.word "Stream", false⟩], [⟨.word "Module", false⟩], [⟨.word "Result", false⟩], [⟨.word "Union", false⟩], [⟨.word "NonEmpty", false⟩], [⟨.word "Set", false⟩]],
      .term ⟨.tag .ident, false⟩,
      .opt (
        .seq [
          .term ⟨.tag .dot, false⟩,
          .term ⟨.tag .ident, false⟩
        ])
    ]

/-- A type written with a trailing `?`. -/
def «optional_type» : Rule where
  section_ := .types
  name := "optional_type"
  body :=
    .seq [
      .alt [
        .seq [
          .alt [
            .rule "declared_builtin_type",
            .rule "named_type"
          ],
          .opt (
            .rule "declared_type_arguments")
        ],
        .rule "declared_angle_builtin_type",
        .seq [
          .rule "named_type",
          .rule "declared_angle_arguments"
        ]
      ],
      .term ⟨.tag .question, false⟩
    ]

/-- The close of type arguments opened with `[`: `]`, or `>` with the same meaning (`List[Int>`), which inside the brackets cannot be a comparison. -/
def «type_arguments» : Rule where
  section_ := .types
  name := "type_arguments"
  body :=
    .seq [
      .term ⟨.tag .lBracket, false⟩,
      .opt (
        .seq [
          .rule "type_expr",
          .star (
            .seq [
              .term ⟨.tag .comma, false⟩,
              .rule "type_expr"
            ])
        ]),
      .term ⟨.tag .rBracket, false⟩
    ]

/-- A built-in generic type with its arguments in angle brackets, `List<Int>`: the same arguments as in square brackets. A `>>` token closes an argument and this type together (`angle_close_two`). -/
def «angle_builtin_type» : Rule where
  section_ := .types
  name := "angle_builtin_type"
  body :=
    .alt [
        .seq [.term ⟨.word "List", false⟩, .term ⟨.tag .lt, false⟩, .rule "type_expr", .term ⟨.tag .gt, false⟩],
        .seq [.term ⟨.word "List", false⟩, .term ⟨.tag .lt, false⟩, .rule "angle_close_two"],
        .seq [.term ⟨.word "Map", false⟩, .term ⟨.tag .lt, false⟩, .rule "type_expr", .opt (.seq [.term ⟨.tag .comma, false⟩, .rule "type_expr"]), .term ⟨.tag .gt, false⟩],
        .seq [.term ⟨.word "Map", false⟩, .term ⟨.tag .lt, false⟩, .rule "angle_close_two"],
        .seq [.term ⟨.word "Map", false⟩, .term ⟨.tag .lt, false⟩, .rule "type_expr", .term ⟨.tag .comma, false⟩, .rule "angle_close_two"],
        .seq [.term ⟨.word "Stream", false⟩, .term ⟨.tag .lt, false⟩, .rule "type_expr", .term ⟨.tag .gt, false⟩],
        .seq [.term ⟨.word "Stream", false⟩, .term ⟨.tag .lt, false⟩, .rule "angle_close_two"],
        .seq [.term ⟨.word "Module", false⟩, .term ⟨.tag .lt, false⟩, .rule "type_expr", .term ⟨.tag .gt, false⟩],
        .seq [.term ⟨.word "Module", false⟩, .term ⟨.tag .lt, false⟩, .rule "angle_close_two"],
        .seq [.term ⟨.word "Result", false⟩, .term ⟨.tag .lt, false⟩, .rule "type_expr", .opt (.seq [.term ⟨.tag .comma, false⟩, .rule "type_expr"]), .term ⟨.tag .gt, false⟩],
        .seq [.term ⟨.word "Result", false⟩, .term ⟨.tag .lt, false⟩, .rule "angle_close_two"],
        .seq [.term ⟨.word "Result", false⟩, .term ⟨.tag .lt, false⟩, .rule "type_expr", .term ⟨.tag .comma, false⟩, .rule "angle_close_two"],
        .seq [.term ⟨.word "Union", false⟩, .term ⟨.tag .lt, false⟩, .rule "type_expr", .star (.seq [.term ⟨.tag .comma, false⟩, .rule "type_expr"]), .term ⟨.tag .gt, false⟩],
        .seq [.term ⟨.word "Union", false⟩, .term ⟨.tag .lt, false⟩, .star (.seq [.rule "type_expr", .term ⟨.tag .comma, false⟩]), .rule "angle_close_two"],
        .seq [.term ⟨.word "NonEmpty", false⟩, .term ⟨.tag .lt, false⟩, .rule "type_expr", .term ⟨.tag .gt, false⟩],
        .seq [.term ⟨.word "NonEmpty", false⟩, .term ⟨.tag .lt, false⟩, .rule "angle_close_two"],
        .seq [.term ⟨.word "Set", false⟩, .term ⟨.tag .lt, false⟩, .rule "type_expr", .term ⟨.tag .gt, false⟩],
        .seq [.term ⟨.word "Set", false⟩, .term ⟨.tag .lt, false⟩, .rule "angle_close_two"]
      ]

/-- Type arguments of a named type in angle brackets, `Pair<Int, Str>`. -/
def «angle_arguments» : Rule where
  section_ := .types
  name := "angle_arguments"
  body :=
    .alt [
        .seq [.term ⟨.tag .lt, false⟩, .rule "type_expr", .star (.seq [.term ⟨.tag .comma, false⟩, .rule "type_expr"]), .term ⟨.tag .gt, false⟩],
        .seq [.term ⟨.tag .lt, false⟩, .star (.seq [.rule "type_expr", .term ⟨.tag .comma, false⟩]), .rule "angle_close_two"]
      ]

/-- A type in angle-bracket form whose closing `>` is written together with the enclosing type's as one `>>` token: the `List<Int>>` of `List<List<Int>>`. -/
def «angle_close_two» : Rule where
  section_ := .types
  name := "angle_close_two"
  body :=
    .alt [
        .seq [.term ⟨.word "List", false⟩, .term ⟨.tag .lt, false⟩, .rule "type_expr", .term ⟨.tag .gtGt, false⟩],
        .seq [.term ⟨.word "Map", false⟩, .term ⟨.tag .lt, false⟩, .rule "type_expr", .opt (.seq [.term ⟨.tag .comma, false⟩, .rule "type_expr"]), .term ⟨.tag .gtGt, false⟩],
        .seq [.term ⟨.word "Stream", false⟩, .term ⟨.tag .lt, false⟩, .rule "type_expr", .term ⟨.tag .gtGt, false⟩],
        .seq [.term ⟨.word "Module", false⟩, .term ⟨.tag .lt, false⟩, .rule "type_expr", .term ⟨.tag .gtGt, false⟩],
        .seq [.term ⟨.word "Result", false⟩, .term ⟨.tag .lt, false⟩, .rule "type_expr", .opt (.seq [.term ⟨.tag .comma, false⟩, .rule "type_expr"]), .term ⟨.tag .gtGt, false⟩],
        .seq [.term ⟨.word "Union", false⟩, .term ⟨.tag .lt, false⟩, .rule "type_expr", .star (.seq [.term ⟨.tag .comma, false⟩, .rule "type_expr"]), .term ⟨.tag .gtGt, false⟩],
        .seq [.term ⟨.word "NonEmpty", false⟩, .term ⟨.tag .lt, false⟩, .rule "type_expr", .term ⟨.tag .gtGt, false⟩],
        .seq [.term ⟨.word "Set", false⟩, .term ⟨.tag .lt, false⟩, .rule "type_expr", .term ⟨.tag .gtGt, false⟩],
        .seq [.rule "named_type", .term ⟨.tag .lt, false⟩, .rule "type_expr", .star (.seq [.term ⟨.tag .comma, false⟩, .rule "type_expr"]), .term ⟨.tag .gtGt, false⟩]
      ]

def «square_close» : Rule where
  section_ := .types
  name := "square_close"
  body :=
    .alt [
        .term ⟨.tag .rBracket, false⟩,
        .term ⟨.tag .gt, false⟩
      ]

/-- The type of a binding, a declared function's parameter or result, or a type alias: a `type_expr` whose arguments opened with `[` may also close with `>` (`square_close`), `List[Int>`. In a conversion or a pattern, inside an expression, they close with `]` only. -/
def «declared_type_expr» : Rule where
  section_ := .types
  name := "declared_type_expr"
  body :=
    .alt [
      .rule "callable_type",
      .seq [
        .alt [
          .rule "declared_builtin_type",
          .rule "named_type"
        ],
        .opt (
          .rule "declared_type_arguments"),
        .opt (
          .term ⟨.tag .question, false⟩)
      ],
      .seq [
        .alt [
          .rule "declared_angle_builtin_type",
          .seq [
            .rule "named_type",
            .rule "declared_angle_arguments"
          ]
        ],
        .opt (
          .term ⟨.tag .question, false⟩)
      ]
    ]

def «declared_builtin_type» : Rule where
  section_ := .types
  name := "declared_builtin_type"
  body :=
    .alt [
      .seq [
        .term ⟨.word "List", false⟩,
        .term ⟨.tag .lBracket, false⟩,
        .rule "declared_type_expr",
        .rule "square_close"
      ],
      .seq [
        .term ⟨.word "Map", false⟩,
        .term ⟨.tag .lBracket, false⟩,
        .rule "declared_type_expr",
        .opt (
          .seq [
            .term ⟨.tag .comma, false⟩,
            .rule "declared_type_expr"
          ]),
        .rule "square_close"
      ],
      .seq [
        .term ⟨.word "Stream", false⟩,
        .term ⟨.tag .lBracket, false⟩,
        .rule "declared_type_expr",
        .rule "square_close"
      ],
      .seq [
        .term ⟨.word "Module", false⟩,
        .term ⟨.tag .lBracket, false⟩,
        .rule "declared_type_expr",
        .rule "square_close"
      ],
      .seq [
        .term ⟨.word "Result", false⟩,
        .term ⟨.tag .lBracket, false⟩,
        .rule "declared_type_expr",
        .opt (
          .seq [
            .term ⟨.tag .comma, false⟩,
            .rule "declared_type_expr"
          ]),
        .rule "square_close"
      ],
      .seq [
        .term ⟨.word "Union", false⟩,
        .term ⟨.tag .lBracket, false⟩,
        .rule "declared_type_expr",
        .star (
          .seq [
            .term ⟨.tag .comma, false⟩,
            .rule "declared_type_expr"
          ]),
        .rule "square_close"
      ],
      .seq [
        .term ⟨.word "NonEmpty", false⟩,
        .term ⟨.tag .lBracket, false⟩,
        .rule "declared_type_expr",
        .rule "square_close"
      ],
      .seq [
        .term ⟨.word "Set", false⟩,
        .term ⟨.tag .lBracket, false⟩,
        .rule "declared_type_expr",
        .rule "square_close"
      ],
      .seq [.term ⟨.word "List", false⟩, .term ⟨.tag .lBracket, false⟩, .rule "declared_angle_close_two"],
      .seq [.term ⟨.word "Map", false⟩, .term ⟨.tag .lBracket, false⟩, .rule "declared_angle_close_two"],
      .seq [.term ⟨.word "Map", false⟩, .term ⟨.tag .lBracket, false⟩, .rule "declared_type_expr", .term ⟨.tag .comma, false⟩, .rule "declared_angle_close_two"],
      .seq [.term ⟨.word "Stream", false⟩, .term ⟨.tag .lBracket, false⟩, .rule "declared_angle_close_two"],
      .seq [.term ⟨.word "Module", false⟩, .term ⟨.tag .lBracket, false⟩, .rule "declared_angle_close_two"],
      .seq [.term ⟨.word "Result", false⟩, .term ⟨.tag .lBracket, false⟩, .rule "declared_angle_close_two"],
      .seq [.term ⟨.word "Result", false⟩, .term ⟨.tag .lBracket, false⟩, .rule "declared_type_expr", .term ⟨.tag .comma, false⟩, .rule "declared_angle_close_two"],
      .seq [.term ⟨.word "Union", false⟩, .term ⟨.tag .lBracket, false⟩, .star (.seq [.rule "declared_type_expr", .term ⟨.tag .comma, false⟩]), .rule "declared_angle_close_two"],
      .seq [.term ⟨.word "NonEmpty", false⟩, .term ⟨.tag .lBracket, false⟩, .rule "declared_angle_close_two"],
      .seq [.term ⟨.word "Set", false⟩, .term ⟨.tag .lBracket, false⟩, .rule "declared_angle_close_two"]
    ]

def «declared_type_arguments» : Rule where
  section_ := .types
  name := "declared_type_arguments"
  body :=
    .alt [
        .seq [.term ⟨.tag .lBracket, false⟩, .term ⟨.tag .rBracket, false⟩],
        .seq [.term ⟨.tag .lBracket, false⟩, .rule "declared_type_expr", .star (.seq [.term ⟨.tag .comma, false⟩, .rule "declared_type_expr"]), .rule "square_close"],
        .seq [.term ⟨.tag .lBracket, false⟩, .star (.seq [.rule "declared_type_expr", .term ⟨.tag .comma, false⟩]), .rule "declared_angle_close_two"]
      ]

def «declared_angle_builtin_type» : Rule where
  section_ := .types
  name := "declared_angle_builtin_type"
  body :=
    .alt [
        .seq [.term ⟨.word "List", false⟩, .term ⟨.tag .lt, false⟩, .rule "declared_type_expr", .term ⟨.tag .gt, false⟩],
        .seq [.term ⟨.word "List", false⟩, .term ⟨.tag .lt, false⟩, .rule "declared_angle_close_two"],
        .seq [.term ⟨.word "Map", false⟩, .term ⟨.tag .lt, false⟩, .rule "declared_type_expr", .opt (.seq [.term ⟨.tag .comma, false⟩, .rule "declared_type_expr"]), .term ⟨.tag .gt, false⟩],
        .seq [.term ⟨.word "Map", false⟩, .term ⟨.tag .lt, false⟩, .rule "declared_angle_close_two"],
        .seq [.term ⟨.word "Map", false⟩, .term ⟨.tag .lt, false⟩, .rule "declared_type_expr", .term ⟨.tag .comma, false⟩, .rule "declared_angle_close_two"],
        .seq [.term ⟨.word "Stream", false⟩, .term ⟨.tag .lt, false⟩, .rule "declared_type_expr", .term ⟨.tag .gt, false⟩],
        .seq [.term ⟨.word "Stream", false⟩, .term ⟨.tag .lt, false⟩, .rule "declared_angle_close_two"],
        .seq [.term ⟨.word "Module", false⟩, .term ⟨.tag .lt, false⟩, .rule "declared_type_expr", .term ⟨.tag .gt, false⟩],
        .seq [.term ⟨.word "Module", false⟩, .term ⟨.tag .lt, false⟩, .rule "declared_angle_close_two"],
        .seq [.term ⟨.word "Result", false⟩, .term ⟨.tag .lt, false⟩, .rule "declared_type_expr", .opt (.seq [.term ⟨.tag .comma, false⟩, .rule "declared_type_expr"]), .term ⟨.tag .gt, false⟩],
        .seq [.term ⟨.word "Result", false⟩, .term ⟨.tag .lt, false⟩, .rule "declared_angle_close_two"],
        .seq [.term ⟨.word "Result", false⟩, .term ⟨.tag .lt, false⟩, .rule "declared_type_expr", .term ⟨.tag .comma, false⟩, .rule "declared_angle_close_two"],
        .seq [.term ⟨.word "Union", false⟩, .term ⟨.tag .lt, false⟩, .rule "declared_type_expr", .star (.seq [.term ⟨.tag .comma, false⟩, .rule "declared_type_expr"]), .term ⟨.tag .gt, false⟩],
        .seq [.term ⟨.word "Union", false⟩, .term ⟨.tag .lt, false⟩, .star (.seq [.rule "declared_type_expr", .term ⟨.tag .comma, false⟩]), .rule "declared_angle_close_two"],
        .seq [.term ⟨.word "NonEmpty", false⟩, .term ⟨.tag .lt, false⟩, .rule "declared_type_expr", .term ⟨.tag .gt, false⟩],
        .seq [.term ⟨.word "NonEmpty", false⟩, .term ⟨.tag .lt, false⟩, .rule "declared_angle_close_two"],
        .seq [.term ⟨.word "Set", false⟩, .term ⟨.tag .lt, false⟩, .rule "declared_type_expr", .term ⟨.tag .gt, false⟩],
        .seq [.term ⟨.word "Set", false⟩, .term ⟨.tag .lt, false⟩, .rule "declared_angle_close_two"]
      ]

def «declared_angle_arguments» : Rule where
  section_ := .types
  name := "declared_angle_arguments"
  body :=
    .alt [
        .seq [.term ⟨.tag .lt, false⟩, .rule "declared_type_expr", .star (.seq [.term ⟨.tag .comma, false⟩, .rule "declared_type_expr"]), .term ⟨.tag .gt, false⟩],
        .seq [.term ⟨.tag .lt, false⟩, .star (.seq [.rule "declared_type_expr", .term ⟨.tag .comma, false⟩]), .rule "declared_angle_close_two"]
      ]

/-- As `angle_close_two`, in a declared type: the `List[Int>>` of `Map[Str, List[Int>>` too. -/
def «declared_angle_close_two» : Rule where
  section_ := .types
  name := "declared_angle_close_two"
  body :=
    .alt [
        .seq [.term ⟨.word "List", false⟩, .term ⟨.tag .lt, false⟩, .rule "declared_type_expr", .term ⟨.tag .gtGt, false⟩],
        .seq [.term ⟨.word "Map", false⟩, .term ⟨.tag .lt, false⟩, .rule "declared_type_expr", .opt (.seq [.term ⟨.tag .comma, false⟩, .rule "declared_type_expr"]), .term ⟨.tag .gtGt, false⟩],
        .seq [.term ⟨.word "Stream", false⟩, .term ⟨.tag .lt, false⟩, .rule "declared_type_expr", .term ⟨.tag .gtGt, false⟩],
        .seq [.term ⟨.word "Module", false⟩, .term ⟨.tag .lt, false⟩, .rule "declared_type_expr", .term ⟨.tag .gtGt, false⟩],
        .seq [.term ⟨.word "Result", false⟩, .term ⟨.tag .lt, false⟩, .rule "declared_type_expr", .opt (.seq [.term ⟨.tag .comma, false⟩, .rule "declared_type_expr"]), .term ⟨.tag .gtGt, false⟩],
        .seq [.term ⟨.word "Union", false⟩, .term ⟨.tag .lt, false⟩, .rule "declared_type_expr", .star (.seq [.term ⟨.tag .comma, false⟩, .rule "declared_type_expr"]), .term ⟨.tag .gtGt, false⟩],
        .seq [.term ⟨.word "NonEmpty", false⟩, .term ⟨.tag .lt, false⟩, .rule "declared_type_expr", .term ⟨.tag .gtGt, false⟩],
        .seq [.term ⟨.word "Set", false⟩, .term ⟨.tag .lt, false⟩, .rule "declared_type_expr", .term ⟨.tag .gtGt, false⟩],
        .seq [.rule "named_type", .term ⟨.tag .lt, false⟩, .rule "declared_type_expr", .star (.seq [.term ⟨.tag .comma, false⟩, .rule "declared_type_expr"]), .term ⟨.tag .gtGt, false⟩],
        .seq [.term ⟨.word "List", false⟩, .term ⟨.tag .lBracket, false⟩, .rule "declared_type_expr", .term ⟨.tag .gtGt, false⟩],
        .seq [.term ⟨.word "Map", false⟩, .term ⟨.tag .lBracket, false⟩, .rule "declared_type_expr", .opt (.seq [.term ⟨.tag .comma, false⟩, .rule "declared_type_expr"]), .term ⟨.tag .gtGt, false⟩],
        .seq [.term ⟨.word "Stream", false⟩, .term ⟨.tag .lBracket, false⟩, .rule "declared_type_expr", .term ⟨.tag .gtGt, false⟩],
        .seq [.term ⟨.word "Module", false⟩, .term ⟨.tag .lBracket, false⟩, .rule "declared_type_expr", .term ⟨.tag .gtGt, false⟩],
        .seq [.term ⟨.word "Result", false⟩, .term ⟨.tag .lBracket, false⟩, .rule "declared_type_expr", .opt (.seq [.term ⟨.tag .comma, false⟩, .rule "declared_type_expr"]), .term ⟨.tag .gtGt, false⟩],
        .seq [.term ⟨.word "Union", false⟩, .term ⟨.tag .lBracket, false⟩, .rule "declared_type_expr", .star (.seq [.term ⟨.tag .comma, false⟩, .rule "declared_type_expr"]), .term ⟨.tag .gtGt, false⟩],
        .seq [.term ⟨.word "NonEmpty", false⟩, .term ⟨.tag .lBracket, false⟩, .rule "declared_type_expr", .term ⟨.tag .gtGt, false⟩],
        .seq [.term ⟨.word "Set", false⟩, .term ⟨.tag .lBracket, false⟩, .rule "declared_type_expr", .term ⟨.tag .gtGt, false⟩],
        .seq [.rule "named_type", .term ⟨.tag .lBracket, false⟩, .rule "declared_type_expr", .star (.seq [.term ⟨.tag .comma, false⟩, .rule "declared_type_expr"]), .term ⟨.tag .gtGt, false⟩]
      ]

/-- The type after `as`: a named type takes no angle-bracket arguments there, so `n as Int < limit` stays a comparison. -/
def «conversion_type» : Rule where
  section_ := .types
  name := "conversion_type"
  body :=
    .alt [
        .rule "conversion_callable_type",
        .seq [.alt [
        .rule "builtin_type",
        .rule "named_type"
      ], .opt (.rule "type_arguments"), .opt (.term ⟨.tag .question, false⟩)],
        .seq [.rule "angle_builtin_type", .opt (.term ⟨.tag .question, false⟩)]
      ]

/-- A callable type after `as`: its return type ends the conversion, so it is a `conversion_type` too. -/
def «conversion_callable_type» : Rule where
  section_ := .types
  name := "conversion_callable_type"
  body :=
    .alt [
        .seq [.term ⟨.keyword .«proc», false⟩, .seq [.term ⟨.tag .lParen, false⟩, .rule "parameters", .term ⟨.tag .rParen, false⟩], .opt (.rule "effects"), .seq [.term ⟨.tag .arrow, false⟩, .rule "conversion_type"]],
        .seq [.term ⟨.keyword .«pure», false⟩, .seq [.term ⟨.tag .lParen, false⟩, .rule "parameters", .term ⟨.tag .rParen, false⟩], .seq [.term ⟨.tag .arrow, false⟩, .rule "conversion_type"]]
      ]

def «run_statement» : Rule where
  section_ := .commands
  name := "run_statement"
  body :=
    .seq [
      .not [[⟨.keyword .«run», false⟩, ⟨.tag .equals, false⟩], [⟨.keyword .«run», false⟩, ⟨.tag .plus, false⟩, ⟨.tag .equals, true⟩], [⟨.keyword .«run», false⟩, ⟨.tag .minus, false⟩, ⟨.tag .equals, true⟩], [⟨.keyword .«run», false⟩, ⟨.tag .star, false⟩, ⟨.tag .equals, true⟩], [⟨.keyword .«run», false⟩, ⟨.tag .slash, false⟩, ⟨.tag .equals, true⟩], [⟨.keyword .«run», false⟩, ⟨.tag .percent, false⟩, ⟨.tag .equals, true⟩]],
      .rule "run_form",
      .opt (
        .term ⟨.tag .question, false⟩),
      .star (
        .seq [
          .term ⟨.tag .pipeGt, false⟩,
          .rule "pipe_stage"
        ])
    ]

def «named_command» : Rule where
  section_ := .commands
  name := "named_command"
  body :=
    .alt [
      .seq [
        .not [[⟨.word "tempdir", false⟩, ⟨.tag .ident, false⟩, ⟨.word "at", false⟩], [⟨.word "exit", false⟩], [⟨.word "fail", false⟩], [⟨.word "test", false⟩, ⟨.tag .ident, false⟩], [⟨.word "test", false⟩, ⟨.tag .procIdent, false⟩]],
        .nameStatement .procCommand,
        .seq [
          .term ⟨.name, false⟩,
          .star (
            .seq [
              .term ⟨.tag .dot, false⟩,
              .term ⟨.name, false⟩
            ]),
          .not [[⟨.tag .dot, false⟩], [⟨.tag .equals, false⟩]],
          .opt (
            .seq [
              .rule "command_argument",
              .star (
                .rule "command_argument")
            ])
        ]
      ],
      .seq [
        .term ⟨.word "exit", false⟩,
        .peek [[⟨.tag .newline, false⟩], [⟨.tag .semicolon, false⟩], [⟨.tag .rBrace, false⟩]]
      ],
      .seq [
        .term ⟨.word "fail", false⟩,
        .peek [[⟨.tag .newline, false⟩], [⟨.tag .semicolon, false⟩], [⟨.tag .rBrace, false⟩], [⟨.tag .comma, true⟩]]
      ]
    ]

def «print_statement» : Rule where
  section_ := .commands
  name := "print_statement"
  body :=
    .seq [
      .nameStatement .command,
      .seq [
        .alt [
          .term ⟨.word "print", false⟩,
          .term ⟨.word "eprint", false⟩
        ],
        .not [[⟨.tag .equals, false⟩]],
        .opt (
          .seq [
            .not [[⟨.keyword .«when», false⟩], [⟨.keyword .«unless», false⟩]],
            .rule "command_argument",
            .star (
              .seq [
                .not [[⟨.keyword .«when», false⟩], [⟨.keyword .«unless», false⟩]],
                .rule "command_argument"
              ])
          ]),
        .opt (
          .term ⟨.tag .question, false⟩),
        .opt (
          .rule "postfix_guard")
      ]
    ]

def «env_assignment» : Rule where
  section_ := .commands
  name := "env_assignment"
  body :=
    .seq [
      .term ⟨.tag .ident, false⟩,
      .term ⟨.tag .equals, false⟩,
      .rule "command_argument"
    ]

def «command_argument» : Rule where
  section_ := .commands
  name := "command_argument"
  body :=
    .alt [
      .rule "call_argument_chain",
      .seq [
        .term ⟨.tag .at, false⟩,
        .alt [
          .term ⟨.tag .ident, true⟩,
          .term ⟨.tag .globString, true⟩,
          .seq [
            .term ⟨.tag .lParen, true⟩,
            .rule "expression",
            .term ⟨.tag .rParen, false⟩
          ]
        ]
      ],
      .seq [
        .term ⟨.tag .lParen, false⟩,
        .rule "expression",
        .term ⟨.tag .rParen, false⟩
      ],
      .seq [
        .alt [
          .term ⟨.tag .pathString, false⟩,
          .term ⟨.tag .globString, false⟩,
          .term ⟨.tag .envString, false⟩,
          .term ⟨.tag .pathFmtString, false⟩,
          .term ⟨.tag .fmtString, false⟩
        ],
        .star (
          .rule "glued_postfix"),
        .not [[⟨.tag .dot, true⟩, ⟨.member, false⟩], [⟨.tag .question, true⟩, ⟨.tag .dot, true⟩, ⟨.member, false⟩], [⟨.tag .lBracket, true⟩], [⟨.tag .question, true⟩, ⟨.tag .lBracket, true⟩], [⟨.tag .lParen, true⟩], [⟨.tag .question, true⟩]]
      ],
      .rule "word"
    ]

def «call_argument_chain» : Rule where
  section_ := .commands
  name := "call_argument_chain"
  body :=
    .alt [
      .rule "codec_schema_argument",
      .seq [
        .not [[⟨.word "codec", false⟩, ⟨.tag .dot, true⟩, ⟨.word "decode_as", true⟩, ⟨.tag .lParen, true⟩], [⟨.word "codec", false⟩, ⟨.tag .dot, true⟩, ⟨.word "read_as", true⟩, ⟨.tag .lParen, true⟩]],
        .alt [
          .term ⟨.tag .ident, false⟩,
          .term ⟨.tag .string, false⟩
        ],
        .star (
          .seq [
            .opt (
              .term ⟨.tag .question, true⟩),
            .term ⟨.tag .dot, true⟩,
            .term ⟨.label, true⟩
          ]),
        .alt [
          .seq [
            .term ⟨.tag .lParen, true⟩,
            .rule "call_arguments",
            .term ⟨.tag .rParen, false⟩
          ],
          .seq [
            .opt (
              .term ⟨.tag .question, true⟩),
            .term ⟨.tag .lBracket, true⟩,
            .rule "index",
            .term ⟨.tag .rBracket, false⟩
          ]
        ],
        .star (
          .rule "glued_postfix"),
        .not [[⟨.tag .dot, true⟩, ⟨.member, false⟩], [⟨.tag .question, true⟩, ⟨.tag .dot, true⟩, ⟨.member, false⟩], [⟨.tag .lBracket, true⟩], [⟨.tag .question, true⟩, ⟨.tag .lBracket, true⟩], [⟨.tag .lParen, true⟩], [⟨.tag .question, true⟩]]
      ]
    ]

def «codec_schema_argument» : Rule where
  section_ := .commands
  name := "codec_schema_argument"
  body :=
    .seq [
      .alt [
        .seq [
          .term ⟨.word "codec", false⟩,
          .term ⟨.tag .dot, true⟩,
          .term ⟨.word "decode_as", true⟩,
          .term ⟨.tag .lParen, true⟩,
          .group (
            .seq [
              .seq [
                .star (
                  .term ⟨.tag .newline, false⟩),
                .not [[⟨.tag .at, false⟩], [⟨.tag .dot, false⟩]],
                .opt (
                  .seq [
                    .term ⟨.word "format", false⟩,
                    .term ⟨.tag .colon, false⟩,
                    .star (
                      .term ⟨.tag .newline, false⟩)
                  ]),
                .rule "expression_item",
                .term ⟨.tag .comma, false⟩
              ],
              .seq [
                .star (
                  .term ⟨.tag .newline, false⟩),
                .not [[⟨.tag .at, false⟩], [⟨.tag .dot, false⟩]],
                .opt (
                  .seq [
                    .term ⟨.word "text", false⟩,
                    .term ⟨.tag .colon, false⟩,
                    .star (
                      .term ⟨.tag .newline, false⟩)
                  ]),
                .rule "expression_item",
                .term ⟨.tag .comma, false⟩
              ],
              .star (
                .term ⟨.tag .newline, false⟩),
              .rule "type_expr",
              .star (
                .term ⟨.tag .newline, false⟩)
            ]),
          .term ⟨.tag .rParen, false⟩
        ],
        .seq [
          .term ⟨.word "codec", false⟩,
          .term ⟨.tag .dot, true⟩,
          .term ⟨.word "read_as", true⟩,
          .term ⟨.tag .lParen, true⟩,
          .group (
            .seq [
              .seq [
                .star (
                  .term ⟨.tag .newline, false⟩),
                .not [[⟨.tag .at, false⟩], [⟨.tag .dot, false⟩]],
                .opt (
                  .seq [
                    .term ⟨.word "format", false⟩,
                    .term ⟨.tag .colon, false⟩,
                    .star (
                      .term ⟨.tag .newline, false⟩)
                  ]),
                .rule "expression_item",
                .term ⟨.tag .comma, false⟩
              ],
              .seq [
                .star (
                  .term ⟨.tag .newline, false⟩),
                .not [[⟨.tag .at, false⟩], [⟨.tag .dot, false⟩]],
                .opt (
                  .seq [
                    .term ⟨.word "path", false⟩,
                    .term ⟨.tag .colon, false⟩,
                    .star (
                      .term ⟨.tag .newline, false⟩)
                  ]),
                .rule "expression_item",
                .term ⟨.tag .comma, false⟩
              ],
              .star (
                .term ⟨.tag .newline, false⟩),
              .rule "type_expr",
              .star (
                .term ⟨.tag .newline, false⟩)
            ]),
          .term ⟨.tag .rParen, false⟩
        ]
      ],
      .star (
        .rule "glued_postfix"),
      .not [[⟨.tag .dot, true⟩, ⟨.member, false⟩], [⟨.tag .question, true⟩, ⟨.tag .dot, true⟩, ⟨.member, false⟩], [⟨.tag .lBracket, true⟩], [⟨.tag .question, true⟩, ⟨.tag .lBracket, true⟩], [⟨.tag .lParen, true⟩], [⟨.tag .question, true⟩]]
    ]

def «glued_postfix» : Rule where
  section_ := .commands
  name := "glued_postfix"
  body :=
    .alt [
      .seq [
        .term ⟨.tag .dot, true⟩,
        .rule "member_access"
      ],
      .seq [
        .term ⟨.tag .question, true⟩,
        .term ⟨.tag .dot, true⟩,
        .rule "member_access"
      ],
      .seq [
        .term ⟨.tag .lBracket, true⟩,
        .rule "index",
        .term ⟨.tag .rBracket, false⟩
      ],
      .seq [
        .term ⟨.tag .question, true⟩,
        .term ⟨.tag .lBracket, true⟩,
        .rule "index",
        .term ⟨.tag .rBracket, false⟩
      ],
      .seq [
        .term ⟨.tag .lParen, true⟩,
        .rule "call_arguments",
        .term ⟨.tag .rParen, false⟩
      ],
      .seq [
        .term ⟨.tag .question, true⟩
      ]
    ]

def «word» : Rule where
  section_ := .commands
  name := "word"
  body :=
    .seq [
      .wordStart,
      .seq [
        .alt [
          .seq [
            .not [[⟨.tag .pathString, false⟩], [⟨.tag .globString, false⟩], [⟨.tag .envString, false⟩], [⟨.tag .pathFmtString, false⟩], [⟨.tag .fmtString, false⟩]],
            .term ⟨.wordPart false, false⟩
          ],
          .term ⟨.tag .string, false⟩,
          .rule "dollar_name",
          .seq [
            .term ⟨.tag .dollarLBrace, false⟩,
            .rule "expression",
            .term ⟨.tag .rBrace, false⟩
          ]
        ],
        .star (
          .alt [
            .term ⟨.wordPart false, true⟩,
            .term ⟨.tag .string, true⟩,
            .seq [
              .term ⟨.tag .dollarIdent, true⟩,
              .star (
                .rule "dollar_suffix")
            ],
            .seq [
              .term ⟨.tag .dollarLBrace, true⟩,
              .rule "expression",
              .term ⟨.tag .rBrace, false⟩
            ]
          ]),
        .not [[⟨.wordPart false, true⟩], [⟨.tag .string, true⟩], [⟨.tag .dollarIdent, true⟩], [⟨.tag .dollarLBrace, true⟩], [⟨.tag .lParen, true⟩]]
      ]
    ]

def «dollar_name» : Rule where
  section_ := .commands
  name := "dollar_name"
  body :=
    .seq [
      .term ⟨.tag .dollarIdent, false⟩,
      .star (
        .rule "dollar_suffix")
    ]

def «dollar_suffix» : Rule where
  section_ := .commands
  name := "dollar_suffix"
  body :=
    .alt [
      .seq [
        .term ⟨.tag .dot, true⟩,
        .term ⟨.label, true⟩
      ],
      .seq [
        .term ⟨.tag .lParen, true⟩,
        .rule "call_arguments",
        .term ⟨.tag .rParen, false⟩
      ]
    ]

def «run_form» : Rule where
  section_ := .commands
  name := "run_form"
  body :=
    .seq [
      .rule "run_segment",
      .star (
        .seq [
          .term ⟨.tag .pipe, false⟩,
          .rule "run_segment"
        ])
    ]

def «run_end» : Rule where
  section_ := .commands
  name := "run_end"
  body :=
    .peek [[⟨.tag .newline, false⟩], [⟨.tag .semicolon, false⟩], [⟨.tag .rBrace, false⟩], [⟨.tag .question, false⟩], [⟨.tag .lBrace, false⟩], [⟨.tag .pipeGt, false⟩], [⟨.groupedEnd false, false⟩]]

def «run_segment» : Rule where
  section_ := .commands
  name := "run_segment"
  body :=
    .seq [
      .term ⟨.keyword .«run», false⟩,
      .alt [
        .seq [
          .term ⟨.tag .dot, true⟩,
          .rule "run_member"
        ],
        .seq [
          .not [[⟨.tag .dot, true⟩]],
          .not [[⟨.tag .rParen, false⟩], [⟨.tag .rBracket, false⟩], [⟨.tag .rBrace, false⟩], [⟨.tag .comma, false⟩], [⟨.tag .semicolon, false⟩], [⟨.tag .newline, false⟩], [⟨.tag .eqEq, false⟩], [⟨.tag .bangEq, false⟩], [⟨.tag .questionQuestion, false⟩], [⟨.tag .question, false⟩], [⟨.tag .pipeGt, false⟩], [⟨.tag .plus, false⟩], [⟨.tag .star, false⟩], [⟨.tag .percent, false⟩], [⟨.tag .lt, false⟩], [⟨.tag .gt, false⟩], [⟨.tag .le, false⟩], [⟨.tag .ge, false⟩], [⟨.keyword .«and», false⟩], [⟨.keyword .«or», false⟩]]
        ]
      ],
      .opt (
        .rule "run_options"),
      .not [[⟨.tag .minus, false⟩, ⟨.tag .minus, true⟩, ⟨.word "timeout", false⟩], [⟨.tag .minus, false⟩, ⟨.tag .minus, true⟩, ⟨.word "cpumax", false⟩], [⟨.tag .minus, false⟩, ⟨.tag .minus, true⟩, ⟨.word "accept", false⟩]],
      .alt [
        .not [[⟨.tag .minus, false⟩, ⟨.tag .minus, true⟩]],
        .peek [[⟨.tag .minus, false⟩, ⟨.tag .minus, true⟩, ⟨.tag .ident, false⟩]]
      ],
      .star (
        .rule "env_assignment"),
      .alt [
        .seq [
          .term ⟨.tag .lParen, false⟩,
          .term ⟨.tag .newline, false⟩,
          .rule "command_argument",
          .star (
            .alt [
              .term ⟨.tag .newline, false⟩,
              .rule "redirection",
              .seq [
                .not [[⟨.tag .rParen, false⟩]],
                .rule "run_argument"
              ]
            ]),
          .term ⟨.tag .rParen, false⟩
        ],
        .seq [
          .rule "run_argument",
          .star (
            .alt [
              .rule "redirection",
              .rule "run_argument"
            ])
        ]
      ]
    ]

def «run_options» : Rule where
  section_ := .commands
  name := "run_options"
  body :=
    .alt [
      .seq [
        .rule "timeout_option"
      ],
      .seq [
        .rule "timeout_option",
        .rule "cpumax_option"
      ],
      .seq [
        .rule "timeout_option",
        .rule "cpumax_option",
        .rule "accept_option"
      ],
      .seq [
        .rule "timeout_option",
        .rule "accept_option"
      ],
      .seq [
        .rule "timeout_option",
        .rule "accept_option",
        .rule "cpumax_option"
      ],
      .seq [
        .rule "cpumax_option"
      ],
      .seq [
        .rule "cpumax_option",
        .rule "timeout_option"
      ],
      .seq [
        .rule "cpumax_option",
        .rule "timeout_option",
        .rule "accept_option"
      ],
      .seq [
        .rule "cpumax_option",
        .rule "accept_option"
      ],
      .seq [
        .rule "cpumax_option",
        .rule "accept_option",
        .rule "timeout_option"
      ],
      .seq [
        .rule "accept_option"
      ],
      .seq [
        .rule "accept_option",
        .rule "timeout_option"
      ],
      .seq [
        .rule "accept_option",
        .rule "timeout_option",
        .rule "cpumax_option"
      ],
      .seq [
        .rule "accept_option",
        .rule "cpumax_option"
      ],
      .seq [
        .rule "accept_option",
        .rule "cpumax_option",
        .rule "timeout_option"
      ]
    ]

def «timeout_option» : Rule where
  section_ := .commands
  name := "timeout_option"
  body :=
    .seq [
      .term ⟨.tag .minus, false⟩,
      .term ⟨.tag .minus, true⟩,
      .term ⟨.word "timeout", false⟩,
      .term ⟨.tag .equals, false⟩,
      .rule "run_option_value"
    ]

def «cpumax_option» : Rule where
  section_ := .commands
  name := "cpumax_option"
  body :=
    .seq [
      .term ⟨.tag .minus, false⟩,
      .term ⟨.tag .minus, true⟩,
      .term ⟨.word "cpumax", false⟩,
      .term ⟨.tag .equals, false⟩,
      .rule "run_option_value"
    ]

def «accept_option» : Rule where
  section_ := .commands
  name := "accept_option"
  body :=
    .seq [
      .term ⟨.tag .minus, false⟩,
      .term ⟨.tag .minus, true⟩,
      .term ⟨.word "accept", false⟩,
      .term ⟨.tag .equals, false⟩,
      .rule "run_option_value"
    ]

def «run_member» : Rule where
  section_ := .commands
  name := "run_member"
  body :=
    .alt [
      .term ⟨.word "status", true⟩,
      .term ⟨.word "text", true⟩,
      .term ⟨.word "bytes", true⟩,
      .seq [
        .term ⟨.word "capture", true⟩,
        .term ⟨.tag .minus, false⟩,
        .term ⟨.tag .minus, true⟩,
        .term ⟨.word "text", true⟩
      ],
      .seq [
        .term ⟨.word "capture", true⟩,
        .term ⟨.tag .minus, false⟩,
        .term ⟨.tag .minus, true⟩,
        .term ⟨.word "bytes", true⟩
      ],
      .seq [
        .term ⟨.keyword .«stream», true⟩,
        .term ⟨.tag .minus, false⟩,
        .term ⟨.tag .minus, true⟩,
        .term ⟨.word "text", true⟩
      ],
      .seq [
        .term ⟨.keyword .«stream», true⟩,
        .term ⟨.tag .minus, false⟩,
        .term ⟨.tag .minus, true⟩,
        .term ⟨.word "bytes", true⟩
      ]
    ]

def «run_option_value» : Rule where
  section_ := .commands
  name := "run_option_value"
  body :=
    .alt [
      .rule "codec_schema_argument",
      .term ⟨.tag .int, false⟩,
      .term ⟨.tag .duration, false⟩,
      .seq [
        .term ⟨.tag .ident, false⟩,
        .not [[⟨.tag .dot, true⟩], [⟨.tag .lParen, true⟩], [⟨.tag .lBracket, true⟩]]
      ],
      .seq [
        .not [[⟨.word "codec", false⟩, ⟨.tag .dot, true⟩, ⟨.word "decode_as", true⟩, ⟨.tag .lParen, true⟩], [⟨.word "codec", false⟩, ⟨.tag .dot, true⟩, ⟨.word "read_as", true⟩, ⟨.tag .lParen, true⟩]],
        .term ⟨.tag .ident, false⟩,
        .peek [[⟨.tag .dot, true⟩], [⟨.tag .lParen, true⟩], [⟨.tag .lBracket, true⟩]],
        .plus (
          .rule "glued_postfix"),
        .not [[⟨.tag .dot, true⟩, ⟨.member, false⟩], [⟨.tag .question, true⟩, ⟨.tag .dot, true⟩, ⟨.member, false⟩], [⟨.tag .lBracket, true⟩], [⟨.tag .question, true⟩, ⟨.tag .lBracket, true⟩], [⟨.tag .lParen, true⟩], [⟨.tag .question, true⟩]]
      ],
      .seq [
        .not [[⟨.tag .int, false⟩], [⟨.tag .duration, false⟩], [⟨.tag .ident, false⟩]],
        .rule "primary",
        .star (
          .rule "glued_postfix"),
        .not [[⟨.tag .dot, true⟩, ⟨.member, false⟩], [⟨.tag .question, true⟩, ⟨.tag .dot, true⟩, ⟨.member, false⟩], [⟨.tag .lBracket, true⟩], [⟨.tag .question, true⟩, ⟨.tag .lBracket, true⟩], [⟨.tag .lParen, true⟩], [⟨.tag .question, true⟩]]
      ]
    ]

def «run_argument» : Rule where
  section_ := .commands
  name := "run_argument"
  body :=
    .seq [
      .not [[⟨.tag .lBrace, false⟩], [⟨.tag .gt, false⟩], [⟨.tag .gtGt, false⟩], [⟨.tag .lt, false⟩], [⟨.tag .errorGt, false⟩], [⟨.tag .errorGtGt, false⟩], [⟨.word "2", false⟩, ⟨.tag .gt, true⟩], [⟨.word "2", false⟩, ⟨.tag .gtGt, true⟩]],
      .rule "command_argument"
    ]

def «redirection» : Rule where
  section_ := .commands
  name := "redirection"
  body :=
    .seq [
      .alt [
        .term ⟨.tag .gt, false⟩,
        .term ⟨.tag .gtGt, false⟩,
        .term ⟨.tag .lt, false⟩,
        .seq [
          .term ⟨.word "2", false⟩,
          .term ⟨.tag .gt, true⟩
        ],
        .seq [
          .term ⟨.word "2", false⟩,
          .term ⟨.tag .gtGt, true⟩
        ],
        .seq [
          .term ⟨.tag .gt, false⟩,
          .term ⟨.tag .amp, false⟩
        ],
        .seq [
          .term ⟨.tag .lt, false⟩,
          .term ⟨.tag .amp, false⟩
        ]
      ],
      .alt [
        .seq [
          .term ⟨.tag .bytes, false⟩,
          .star (
            .rule "glued_postfix"),
          .not [[⟨.tag .dot, true⟩, ⟨.member, false⟩], [⟨.tag .question, true⟩, ⟨.tag .dot, true⟩, ⟨.member, false⟩], [⟨.tag .lBracket, true⟩], [⟨.tag .question, true⟩, ⟨.tag .lBracket, true⟩], [⟨.tag .lParen, true⟩], [⟨.tag .question, true⟩]]
        ],
        .seq [
          .not [[⟨.tag .bytes, false⟩]],
          .rule "command_argument"
        ]
      ]
    ]

end Production

/-- The productions, in the order the Rust copy keeps. -/
def productions : List Rule := [
  Production.«program», Production.«statements», Production.«separator», Production.«block»,
  Production.«block_parameters», Production.«top_level_declaration», Production.«compound_statement», Production.«simple_statement»,
  Production.«use_statement», Production.«binding», Production.«var_without_value», Production.«binding_rest», Production.«binding_target»,
  Production.«destructure_field», Production.«type_declaration», Production.«int_bounds», Production.«int_bound»,
  Production.«nominal_type_declaration», Production.«record_schema», Production.«schema_field», Production.«module_contract»,
  Production.«contract_entry», Production.«enum_declaration», Production.«error_declaration», Production.«error_variant»,
  Production.«proc_declaration», Production.«pure_declaration», Production.«stream_declaration», Production.«cli_entry»,
  Production.«test_declaration», Production.«inferred_parameters», Production.«parameters», Production.«parameter», Production.«declared_parameter», Production.«declared_parameters»,
  Production.«effects», Production.«signal_hook», Production.«assignment», Production.«postfix_guard», Production.«if_guard»,
  Production.«guarded_value», Production.«return_statement», Production.«yield_statement», Production.«break_statement»,
  Production.«exit_statement», Production.«fail_statement», Production.«wait_until_statement», Production.«continue_statement»,
  Production.«defer_statement», Production.«assert_statement», Production.«expression_statement», Production.«guarded_expression_statement»,
  Production.«if_statement», Production.«condition», Production.«while_statement», Production.«for_statement»,
  Production.«loop_target»,
  Production.«loop_statement», Production.«without_statement», Production.«atomically_statement», Production.«match_statement»,
  Production.«arm_head», Production.«else_arm_head», Production.«arm_body», Production.«arm_statement»,
  Production.«guard_statement», Production.«guard_condition», Production.«expression_value», Production.«expression_or_run», Production.«expression»,
  Production.«logical», Production.«conjunction», Production.«equality», Production.«pipe_stage»,
  Production.«value_stage», Production.«stage_expression», Production.«stream_stage», Production.«equality_tail»,
  Production.«conjunction_tail», Production.«logical_tail», Production.«equality_operand», Production.«ordering»,
  Production.«membership», Production.«additive», Production.«multiplicative», Production.«conversion»,
  Production.«conversion_tail», Production.«unary», Production.«postfix», Production.«member_access»,
  Production.«index», Production.«call_arguments», Production.«argument», Production.«expression_item»,
  Production.«primary», Production.«contextual_name», Production.«binding_name», Production.«contextual_name_use», Production.«codec_schema_call», Production.«literal», Production.«list_literal»,
  Production.«comprehension», Production.«record_literal», Production.«record_field», Production.«map_comprehension»,
  Production.«if_expression», Production.«match_expression», Production.«match_expression_arm», Production.«arm_value»,
  Production.«record_expression», Production.«retry_expression», Production.«operand», Production.«context_scope»,
  Production.«within_scope», Production.«collect_expression», Production.«head_duration», Production.«backoff_range»,
  Production.«tempdir_scope», Production.«resource_scope», Production.«item_expression», Production.«multiplicative_tail»,
  Production.«additive_tail», Production.«stage_end», Production.«condition_expression», Production.«condition_logical»,
  Production.«condition_conjunction», Production.«condition_equality», Production.«condition_pipe_stage», Production.«condition_value_stage»,
  Production.«condition_stage_expression», Production.«condition_stream_stage», Production.«condition_equality_tail», Production.«condition_conjunction_tail»,
  Production.«condition_logical_tail», Production.«test_pattern», Production.«pattern», Production.«alias_pattern»,
  Production.«typed_pattern», Production.«primary_pattern», Production.«list_pattern», Production.«list_rest»,
  Production.«record_pattern», Production.«record_pattern_field», Production.«condition_primary_pattern», Production.«condition_payload»,
  Production.«condition_test_pattern», Production.«type_expr», Production.«callable_type», Production.«builtin_type»,
  Production.«named_type», Production.«optional_type», Production.«type_arguments», Production.«angle_builtin_type», Production.«angle_arguments», Production.«angle_close_two», Production.«square_close», Production.«declared_type_expr», Production.«declared_builtin_type», Production.«declared_type_arguments», Production.«declared_angle_builtin_type», Production.«declared_angle_arguments», Production.«declared_angle_close_two», Production.«conversion_type», Production.«conversion_callable_type», Production.«run_statement», Production.«named_command»,
  Production.«print_statement», Production.«env_assignment», Production.«command_argument», Production.«call_argument_chain»,
  Production.«codec_schema_argument», Production.«glued_postfix», Production.«word», Production.«dollar_name»,
  Production.«dollar_suffix», Production.«run_form», Production.«run_end», Production.«run_segment»,
  Production.«run_options», Production.«timeout_option», Production.«cpumax_option», Production.«accept_option»,
  Production.«run_member», Production.«run_option_value», Production.«run_argument», Production.«redirection»
]

/-- The XSH grammar. -/
def grammar : Grammar where
  rules := productions
  start := startRule

end Xsh.Syntax.Grammar
