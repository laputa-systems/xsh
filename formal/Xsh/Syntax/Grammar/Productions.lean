import Xsh.Syntax.Grammar.Basic

/-! Generated from `src/syntax/token.rs` and `src/syntax/grammar.rs`.
Do not edit: change the Rust definition and run the ignored test
`syntax::grammar::lean::tests::write_lean_grammar_modules`. -/

namespace Xsh.Syntax.Grammar

def prefixPrecedence : Nat := 8
def prefixOperandPrecedence : Nat := 9
def conversionPrecedence : Nat := 7
def patternTestPrecedence : Nat := 3
def startRule : String := "program"

/-- Every binary operator, loosest first. -/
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

/-- `program` -/
def production0 : Rule where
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

/-- `statements` -/
def production1 : Rule where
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

/-- `separator` -/
def production2 : Rule where
  section_ := .programs
  name := "separator"
  body :=
    .alt [
      .term ⟨.tag .newline, false⟩,
      .term ⟨.tag .semicolon, false⟩
    ]

/-- `block` -/
def production3 : Rule where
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

/-- `block_parameters` -/
def production4 : Rule where
  section_ := .programs
  name := "block_parameters"
  body :=
    .seq [
      .term ⟨.tag .pipe, false⟩,
      .list true true (
        .term ⟨.tag .ident, false⟩),
      .term ⟨.tag .pipe, false⟩
    ]

/-- `top_level_declaration` -/
def production5 : Rule where
  section_ := .programs
  name := "top_level_declaration"
  body :=
    .alt [
      .rule "test_declaration",
      .rule "cli_entry"
    ]

/-- `compound_statement` -/
def production6 : Rule where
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

/-- `simple_statement` -/
def production7 : Rule where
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

/-- `use_statement` -/
def production8 : Rule where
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

/-- `binding` -/
def production9 : Rule where
  section_ := .declarations
  name := "binding"
  body :=
    .seq [
      .alt [
        .term ⟨.keyword .«let», false⟩,
        .term ⟨.keyword .«const», false⟩,
        .term ⟨.keyword .«var», false⟩
      ],
      .rule "binding_rest"
    ]

/-- `binding_rest` -/
def production10 : Rule where
  section_ := .declarations
  name := "binding_rest"
  body :=
    .seq [
      .rule "binding_target",
      .opt (
        .seq [
          .term ⟨.tag .colon, false⟩,
          .rule "type_expr"
        ]),
      .term ⟨.tag .equals, false⟩,
      .rule "expression_or_run"
    ]

/-- `binding_target` -/
def production11 : Rule where
  section_ := .declarations
  name := "binding_target"
  body :=
    .alt [
      .term ⟨.tag .ident, false⟩,
      .seq [
        .term ⟨.tag .lBrace, false⟩,
        .list true false (
          .rule "destructure_field"),
        .term ⟨.tag .rBrace, false⟩
      ]
    ]

/-- `destructure_field` -/
def production12 : Rule where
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

/-- `type_declaration` -/
def production13 : Rule where
  section_ := .declarations
  name := "type_declaration"
  body :=
    .seq [
      .term ⟨.keyword .«type», false⟩,
      .term ⟨.tag .ident, false⟩,
      .opt (
        .seq [
          .term ⟨.tag .lBracket, false⟩,
          .term ⟨.tag .ident, false⟩,
          .star (
            .seq [
              .term ⟨.tag .comma, false⟩,
              .term ⟨.tag .ident, false⟩
            ]),
          .term ⟨.tag .rBracket, false⟩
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
          .rule "type_expr",
          .opt (
            .rule "int_bounds")
        ]
      ]
    ]

/-- `int_bounds` -/
def production14 : Rule where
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

/-- `int_bound` -/
def production15 : Rule where
  section_ := .declarations
  name := "int_bound"
  body :=
    .seq [
      .opt (
        .term ⟨.tag .minus, false⟩),
      .term ⟨.tag .int, false⟩
    ]

/-- `nominal_type_declaration` -/
def production16 : Rule where
  section_ := .declarations
  name := "nominal_type_declaration"
  body :=
    .seq [
      .term ⟨.word "nominal", false⟩,
      .rule "type_declaration"
    ]

/-- `record_schema` -/
def production17 : Rule where
  section_ := .declarations
  name := "record_schema"
  body :=
    .seq [
      .term ⟨.tag .lBrace, false⟩,
      .list true false (
        .rule "schema_field"),
      .term ⟨.tag .rBrace, false⟩
    ]

/-- `schema_field` -/
def production18 : Rule where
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

/-- `module_contract` -/
def production19 : Rule where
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

/-- `contract_entry` -/
def production20 : Rule where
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

/-- `enum_declaration` -/
def production21 : Rule where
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

/-- `error_declaration` -/
def production22 : Rule where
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

/-- `error_variant` -/
def production23 : Rule where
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

/-- `proc_declaration` -/
def production24 : Rule where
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
          .rule "type_expr"
        ]),
      .rule "block"
    ]

/-- `pure_declaration` -/
def production25 : Rule where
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
          .rule "type_expr"
        ]),
      .rule "block"
    ]

/-- `stream_declaration` -/
def production26 : Rule where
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
          .rule "type_expr"
        ]),
      .rule "block"
    ]

/-- `cli_entry` -/
def production27 : Rule where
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
        .rule "parameters",
        .term ⟨.tag .rParen, false⟩
      ],
      .opt (
        .rule "effects"),
      .opt (
        .seq [
          .term ⟨.tag .arrow, false⟩,
          .rule "type_expr"
        ]),
      .opt (
        .seq [
          .term ⟨.keyword .«with», false⟩,
          .rule "condition_expression"
        ]),
      .rule "block"
    ]

/-- `test_declaration` -/
def production28 : Rule where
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

/-- `inferred_parameters` -/
def production29 : Rule where
  section_ := .declarations
  name := "inferred_parameters"
  body :=
    .list true false (
      .alt [
        .rule "parameter",
        .seq [
          .opt (
            .seq [
              .term ⟨.tag .dot, false⟩,
              .term ⟨.tag .dot, true⟩,
              .term ⟨.tag .dot, true⟩
            ]),
          .term ⟨.tag .ident, false⟩,
          .peek [[⟨.tag .comma, false⟩], [⟨.tag .rParen, false⟩]]
        ]
      ])

/-- `parameters` -/
def production30 : Rule where
  section_ := .declarations
  name := "parameters"
  body :=
    .list true false (
      .rule "parameter")

/-- `parameter` -/
def production31 : Rule where
  section_ := .declarations
  name := "parameter"
  body :=
    .alt [
      .seq [
        .term ⟨.tag .ident, false⟩,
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
        .term ⟨.tag .ident, false⟩,
        .term ⟨.tag .equals, false⟩,
        .rule "expression"
      ],
      .seq [
        .seq [
          .term ⟨.tag .dot, false⟩,
          .term ⟨.tag .dot, true⟩,
          .term ⟨.tag .dot, true⟩
        ],
        .term ⟨.tag .ident, false⟩,
        .seq [
          .term ⟨.tag .colon, false⟩,
          .rule "type_expr"
        ]
      ]
    ]

/-- `effects` -/
def production32 : Rule where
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

/-- `signal_hook` -/
def production33 : Rule where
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

/-- `assignment` -/
def production34 : Rule where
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
        .term ⟨.tag .envString, false⟩,
        .term ⟨.tag .equals, false⟩,
        .rule "guarded_value"
      ]
    ]

/-- `postfix_guard` -/
def production35 : Rule where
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

/-- `guarded_value` -/
def production36 : Rule where
  section_ := .statements
  name := "guarded_value"
  body :=
    .alt [
      .seq [
        .rule "expression_item",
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

/-- `return_statement` -/
def production37 : Rule where
  section_ := .statements
  name := "return_statement"
  body :=
    .seq [
      .term ⟨.keyword .«return», false⟩,
      .opt (
        .alt [
          .rule "postfix_guard",
          .rule "guarded_value"
        ])
    ]

/-- `yield_statement` -/
def production38 : Rule where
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

/-- `break_statement` -/
def production39 : Rule where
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
              .rule "postfix_guard")
          ]
        ])
    ]

/-- `exit_statement` -/
def production40 : Rule where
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
          .rule "postfix_guard")
      ]
    ]

/-- `fail_statement` -/
def production41 : Rule where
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
          .rule "postfix_guard")
      ]
    ]

/-- `wait_until_statement` -/
def production42 : Rule where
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

/-- `continue_statement` -/
def production43 : Rule where
  section_ := .statements
  name := "continue_statement"
  body :=
    .seq [
      .term ⟨.keyword .«continue», false⟩,
      .opt (
        .rule "postfix_guard")
    ]

/-- `defer_statement` -/
def production44 : Rule where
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

/-- `assert_statement` -/
def production45 : Rule where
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

/-- `expression_statement` -/
def production46 : Rule where
  section_ := .statements
  name := "expression_statement"
  body :=
    .seq [
      .not [[⟨.keyword .«let», false⟩], [⟨.keyword .«const», false⟩], [⟨.keyword .«var», false⟩], [⟨.keyword .«assert», false⟩], [⟨.keyword .«if», false⟩], [⟨.keyword .«while», false⟩], [⟨.keyword .«for», false⟩], [⟨.keyword .«loop», false⟩], [⟨.keyword .«return», false⟩], [⟨.keyword .«yield», false⟩], [⟨.keyword .«defer», false⟩], [⟨.keyword .«errdefer», false⟩], [⟨.keyword .«break», false⟩], [⟨.keyword .«continue», false⟩], [⟨.keyword .«match», false⟩], [⟨.keyword .«proc», false⟩], [⟨.keyword .«pure», false⟩], [⟨.keyword .«stream», false⟩], [⟨.keyword .«use», false⟩], [⟨.keyword .«guard», false⟩], [⟨.keyword .«with», false⟩], [⟨.keyword .«enum», false⟩], [⟨.keyword .«type», false⟩], [⟨.keyword .«export», false⟩], [⟨.keyword .«run», false⟩], [⟨.word "test", false⟩, ⟨.name, false⟩], [⟨.word "on", false⟩, ⟨.name, false⟩], [⟨.word "on", false⟩, ⟨.tag .int, false⟩], [⟨.word "cli", false⟩, ⟨.tag .ident, false⟩, ⟨.tag .lParen, false⟩], [⟨.word "error", false⟩, ⟨.name, false⟩, ⟨.tag .equals, false⟩], [⟨.word "nominal", false⟩, ⟨.keyword .«type», false⟩], [⟨.word "exit", false⟩, ⟨.tag .question, false⟩], [⟨.word "fail", false⟩, ⟨.tag .question, false⟩]],
      .nameStatement .expression,
      .rule "expression",
      .opt (
        .term ⟨.tag .question, false⟩)
    ]

/-- `guarded_expression_statement` -/
def production47 : Rule where
  section_ := .statements
  name := "guarded_expression_statement"
  body :=
    .seq [
      .not [[⟨.keyword .«let», false⟩], [⟨.keyword .«const», false⟩], [⟨.keyword .«var», false⟩], [⟨.keyword .«assert», false⟩], [⟨.keyword .«if», false⟩], [⟨.keyword .«while», false⟩], [⟨.keyword .«for», false⟩], [⟨.keyword .«loop», false⟩], [⟨.keyword .«return», false⟩], [⟨.keyword .«yield», false⟩], [⟨.keyword .«defer», false⟩], [⟨.keyword .«errdefer», false⟩], [⟨.keyword .«break», false⟩], [⟨.keyword .«continue», false⟩], [⟨.keyword .«match», false⟩], [⟨.keyword .«proc», false⟩], [⟨.keyword .«pure», false⟩], [⟨.keyword .«stream», false⟩], [⟨.keyword .«use», false⟩], [⟨.keyword .«guard», false⟩], [⟨.keyword .«with», false⟩], [⟨.keyword .«enum», false⟩], [⟨.keyword .«type», false⟩], [⟨.keyword .«export», false⟩], [⟨.keyword .«run», false⟩], [⟨.word "test", false⟩, ⟨.name, false⟩], [⟨.word "on", false⟩, ⟨.name, false⟩], [⟨.word "on", false⟩, ⟨.tag .int, false⟩], [⟨.word "cli", false⟩, ⟨.tag .ident, false⟩, ⟨.tag .lParen, false⟩], [⟨.word "error", false⟩, ⟨.name, false⟩, ⟨.tag .equals, false⟩], [⟨.word "nominal", false⟩, ⟨.keyword .«type», false⟩], [⟨.word "exit", false⟩, ⟨.tag .question, false⟩], [⟨.word "fail", false⟩, ⟨.tag .question, false⟩], [⟨.name, false⟩, ⟨.keyword .«when», false⟩], [⟨.name, false⟩, ⟨.keyword .«unless», false⟩], [⟨.keyword .«within», false⟩], [⟨.word "tempdir", false⟩, ⟨.tag .ident, false⟩, ⟨.tag .lBrace, false⟩]],
      .nameStatement .expression,
      .rule "expression",
      .rule "postfix_guard"
    ]

/-- `if_statement` -/
def production48 : Rule where
  section_ := .statements
  name := "if_statement"
  body :=
    .seq [
      .term ⟨.keyword .«if», false⟩,
      .rule "condition",
      .rule "block",
      .star (
        .seq [
          .term ⟨.keyword .«else», false⟩,
          .term ⟨.keyword .«if», false⟩,
          .rule "condition",
          .rule "block"
        ]),
      .opt (
        .seq [
          .term ⟨.keyword .«else», false⟩,
          .rule "block"
        ])
    ]

/-- `condition` -/
def production49 : Rule where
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

/-- `while_statement` -/
def production50 : Rule where
  section_ := .statements
  name := "while_statement"
  body :=
    .seq [
      .term ⟨.keyword .«while», false⟩,
      .rule "condition",
      .rule "block"
    ]

/-- `for_statement` -/
def production51 : Rule where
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
      .rule "binding_target",
      .term ⟨.keyword .«in», false⟩,
      .rule "condition_expression",
      .rule "block"
    ]

/-- `loop_statement` -/
def production52 : Rule where
  section_ := .statements
  name := "loop_statement"
  body :=
    .seq [
      .term ⟨.keyword .«loop», false⟩,
      .rule "block"
    ]

/-- `without_statement` -/
def production53 : Rule where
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

/-- `atomically_statement` -/
def production54 : Rule where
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

/-- `match_statement` -/
def production55 : Rule where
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

/-- `arm_head` -/
def production56 : Rule where
  section_ := .statements
  name := "arm_head"
  body :=
    .seq [
      .not [[⟨.tag .dot, false⟩, ⟨.tag .ident, false⟩]],
      .not [[⟨.word "_", false⟩, ⟨.tag .fatArrow, false⟩]],
      .rule "pattern",
      .opt (
        .seq [
          .term ⟨.keyword .«if», false⟩,
          .rule "expression"
        ]),
      .term ⟨.tag .fatArrow, false⟩
    ]

/-- `else_arm_head` -/
def production57 : Rule where
  section_ := .statements
  name := "else_arm_head"
  body :=
    .seq [
      .term ⟨.keyword .«else», false⟩,
      .term ⟨.tag .fatArrow, false⟩
    ]

/-- `arm_body` -/
def production58 : Rule where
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

/-- `arm_statement` -/
def production59 : Rule where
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

/-- `guard_statement` -/
def production60 : Rule where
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

/-- `guard_condition` -/
def production61 : Rule where
  section_ := .statements
  name := "guard_condition"
  body :=
    .seq [
      .not [[⟨.tag .lBracket, false⟩, ⟨.tag .dollarIdent, false⟩], [⟨.tag .lBracket, false⟩, ⟨.tag .dollarLBrace, false⟩], [⟨.tag .lBracket, false⟩, ⟨.tag .minus, false⟩, ⟨.tag .ident, true⟩], [⟨.tag .lBracket, false⟩, ⟨.tag .lBracket, false⟩, ⟨.tag .dollarIdent, false⟩], [⟨.tag .lBracket, false⟩, ⟨.tag .lBracket, false⟩, ⟨.tag .dollarLBrace, false⟩], [⟨.tag .lBracket, false⟩, ⟨.tag .lBracket, false⟩, ⟨.tag .minus, false⟩, ⟨.tag .ident, true⟩]],
      .rule "expression"
    ]

/-- `expression_or_run` -/
def production62 : Rule where
  section_ := .expressions
  name := "expression_or_run"
  body :=
    .alt [
      .seq [
        .not [[⟨.keyword .«run», false⟩]],
        .rule "expression_item"
      ],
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

/-- `expression` -/
def production63 : Rule where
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

/-- `logical` -/
def production64 : Rule where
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

/-- `conjunction` -/
def production65 : Rule where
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

/-- `equality` -/
def production66 : Rule where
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

/-- `pipe_stage` -/
def production67 : Rule where
  section_ := .expressions
  name := "pipe_stage"
  body :=
    .alt [
      .rule "stream_stage",
      .rule "value_stage"
    ]

/-- `value_stage` -/
def production68 : Rule where
  section_ := .expressions
  name := "value_stage"
  body :=
    .seq [
      .not [[⟨.word "where", false⟩], [⟨.word "map", false⟩], [⟨.word "par-map", false⟩], [⟨.word "each", false⟩], [⟨.word "batch", false⟩], [⟨.word "sort", false⟩], [⟨.word "sort-by", false⟩], [⟨.word "take", false⟩], [⟨.word "drop", false⟩], [⟨.word "first", false⟩], [⟨.word "last", false⟩], [⟨.word "unique-by", false⟩], [⟨.word "enumerate", false⟩], [⟨.word "zip", false⟩], [⟨.word "range", false⟩], [⟨.word "repeat", false⟩], [⟨.word "tee", false⟩], [⟨.word "sum", false⟩], [⟨.word "min", false⟩], [⟨.word "max", false⟩], [⟨.word "group-by", false⟩], [⟨.word "fold", false⟩], [⟨.word "reduce", false⟩], [⟨.word "flat-map", false⟩], [⟨.word "any", false⟩], [⟨.word "all", false⟩], [⟨.word "shuffle", false⟩], [⟨.word "table", false⟩, ⟨.tag .dot, true⟩, ⟨.word "print", true⟩], [⟨.word "text", false⟩, ⟨.tag .dot, true⟩, ⟨.word "lines", true⟩], [⟨.word "bytes", false⟩, ⟨.tag .dot, true⟩, ⟨.word "chunks", true⟩], [⟨.word "json", false⟩, ⟨.tag .dot, true⟩, ⟨.word "lines", true⟩], [⟨.word "json", false⟩, ⟨.tag .dot, true⟩, ⟨.keyword .«stream», true⟩], [⟨.word "count", false⟩], [⟨.word "collect", false⟩], [⟨.word "reduce-by", false⟩]],
      .rule "stage_expression"
    ]

/-- `stage_expression` -/
def production69 : Rule where
  section_ := .expressions
  name := "stage_expression"
  body :=
    .rule "logical"

/-- `stream_stage` -/
def production70 : Rule where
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

/-- `equality_tail` -/
def production71 : Rule where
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

/-- `conjunction_tail` -/
def production72 : Rule where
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

/-- `logical_tail` -/
def production73 : Rule where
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

/-- `equality_operand` -/
def production74 : Rule where
  section_ := .expressions
  name := "equality_operand"
  body :=
    .alt [
      .rule "membership",
      .rule "additive"
    ]

/-- `ordering` -/
def production75 : Rule where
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

/-- `membership` -/
def production76 : Rule where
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

/-- `additive` -/
def production77 : Rule where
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

/-- `multiplicative` -/
def production78 : Rule where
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

/-- `conversion` -/
def production79 : Rule where
  section_ := .expressions
  name := "conversion"
  body :=
    .seq [
      .rule "unary",
      .rule "conversion_tail"
    ]

/-- `conversion_tail` -/
def production80 : Rule where
  section_ := .expressions
  name := "conversion_tail"
  body :=
    .star (
      .seq [
        .term ⟨.word "as", false⟩,
        .rule "type_expr"
      ])

/-- `unary` -/
def production81 : Rule where
  section_ := .expressions
  name := "unary"
  body :=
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
          .rule "postfix")
      ]
    ]

/-- `postfix` -/
def production82 : Rule where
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

/-- `member_access` -/
def production83 : Rule where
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

/-- `index` -/
def production84 : Rule where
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

/-- `call_arguments` -/
def production85 : Rule where
  section_ := .expressions
  name := "call_arguments"
  body :=
    .list true false (
      .rule "argument")

/-- `argument` -/
def production86 : Rule where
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

/-- `expression_item` -/
def production87 : Rule where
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

/-- `primary` -/
def production88 : Rule where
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
            .not [[⟨.keyword .«run», false⟩]],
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
      .rule "item_expression"
    ]

/-- `codec_schema_call` -/
def production89 : Rule where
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

/-- `literal` -/
def production90 : Rule where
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

/-- `list_literal` -/
def production91 : Rule where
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

/-- `comprehension` -/
def production92 : Rule where
  section_ := .expressions
  name := "comprehension"
  body :=
    .seq [
      .term ⟨.keyword .«for», false⟩,
      .rule "binding_target",
      .term ⟨.keyword .«in», false⟩,
      .rule "expression",
      .star (
        .seq [
          .star (
            .term ⟨.tag .newline, false⟩),
          .alt [
            .seq [
              .term ⟨.keyword .«for», false⟩,
              .rule "binding_target",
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

/-- `record_literal` -/
def production93 : Rule where
  section_ := .expressions
  name := "record_literal"
  body :=
    .seq [
      .term ⟨.tag .lBrace, false⟩,
      .list true false (
        .rule "record_field"),
      .term ⟨.tag .rBrace, false⟩
    ]

/-- `record_field` -/
def production94 : Rule where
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

/-- `map_comprehension` -/
def production95 : Rule where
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

/-- `if_expression` -/
def production96 : Rule where
  section_ := .expressions
  name := "if_expression"
  body :=
    .seq [
      .term ⟨.keyword .«if», false⟩,
      .rule "condition",
      .rule "block",
      .star (
        .seq [
          .term ⟨.keyword .«else», false⟩,
          .term ⟨.keyword .«if», false⟩,
          .rule "condition",
          .rule "block"
        ]),
      .term ⟨.keyword .«else», false⟩,
      .rule "block"
    ]

/-- `match_expression` -/
def production97 : Rule where
  section_ := .expressions
  name := "match_expression"
  body :=
    .seq [
      .term ⟨.keyword .«match», false⟩,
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

/-- `match_expression_arm` -/
def production98 : Rule where
  section_ := .expressions
  name := "match_expression_arm"
  body :=
    .seq [
      .rule "arm_head",
      .rule "arm_value"
    ]

/-- `arm_value` -/
def production99 : Rule where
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

/-- `record_expression` -/
def production100 : Rule where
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

/-- `retry_expression` -/
def production101 : Rule where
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

/-- `operand` -/
def production102 : Rule where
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

/-- `context_scope` -/
def production103 : Rule where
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

/-- `within_scope` -/
def production104 : Rule where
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

/-- `collect_expression` -/
def production105 : Rule where
  section_ := .expressions
  name := "collect_expression"
  body :=
    .seq [
      .term ⟨.word "collect", false⟩,
      .rule "block"
    ]

/-- `head_duration` -/
def production106 : Rule where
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

/-- `backoff_range` -/
def production107 : Rule where
  section_ := .expressions
  name := "backoff_range"
  body :=
    .seq [
      .rule "head_duration",
      .term ⟨.tag .dot, false⟩,
      .term ⟨.tag .dot, true⟩,
      .rule "head_duration"
    ]

/-- `tempdir_scope` -/
def production108 : Rule where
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

/-- `resource_scope` -/
def production109 : Rule where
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

/-- `item_expression` -/
def production110 : Rule where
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

/-- `multiplicative_tail` -/
def production111 : Rule where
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

/-- `additive_tail` -/
def production112 : Rule where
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

/-- `stage_end` -/
def production113 : Rule where
  section_ := .expressions
  name := "stage_end"
  body :=
    .peek [[⟨.tag .newline, false⟩], [⟨.tag .semicolon, false⟩], [⟨.tag .rBrace, false⟩], [⟨.tag .pipeGt, false⟩], [⟨.tag .rParen, false⟩], [⟨.tag .rBracket, false⟩], [⟨.tag .comma, false⟩]]

/-- `condition_expression` -/
def production114 : Rule where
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

/-- `condition_logical` -/
def production115 : Rule where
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

/-- `condition_conjunction` -/
def production116 : Rule where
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

/-- `condition_equality` -/
def production117 : Rule where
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

/-- `condition_pipe_stage` -/
def production118 : Rule where
  section_ := .expressions
  name := "condition_pipe_stage"
  body :=
    .alt [
      .rule "condition_stream_stage",
      .rule "condition_value_stage"
    ]

/-- `condition_value_stage` -/
def production119 : Rule where
  section_ := .expressions
  name := "condition_value_stage"
  body :=
    .seq [
      .not [[⟨.word "where", false⟩], [⟨.word "map", false⟩], [⟨.word "par-map", false⟩], [⟨.word "each", false⟩], [⟨.word "batch", false⟩], [⟨.word "sort", false⟩], [⟨.word "sort-by", false⟩], [⟨.word "take", false⟩], [⟨.word "drop", false⟩], [⟨.word "first", false⟩], [⟨.word "last", false⟩], [⟨.word "unique-by", false⟩], [⟨.word "enumerate", false⟩], [⟨.word "zip", false⟩], [⟨.word "range", false⟩], [⟨.word "repeat", false⟩], [⟨.word "tee", false⟩], [⟨.word "sum", false⟩], [⟨.word "min", false⟩], [⟨.word "max", false⟩], [⟨.word "group-by", false⟩], [⟨.word "fold", false⟩], [⟨.word "reduce", false⟩], [⟨.word "flat-map", false⟩], [⟨.word "any", false⟩], [⟨.word "all", false⟩], [⟨.word "shuffle", false⟩], [⟨.word "table", false⟩, ⟨.tag .dot, true⟩, ⟨.word "print", true⟩], [⟨.word "text", false⟩, ⟨.tag .dot, true⟩, ⟨.word "lines", true⟩], [⟨.word "bytes", false⟩, ⟨.tag .dot, true⟩, ⟨.word "chunks", true⟩], [⟨.word "json", false⟩, ⟨.tag .dot, true⟩, ⟨.word "lines", true⟩], [⟨.word "json", false⟩, ⟨.tag .dot, true⟩, ⟨.keyword .«stream», true⟩], [⟨.word "count", false⟩], [⟨.word "collect", false⟩], [⟨.word "reduce-by", false⟩]],
      .rule "condition_stage_expression"
    ]

/-- `condition_stage_expression` -/
def production120 : Rule where
  section_ := .expressions
  name := "condition_stage_expression"
  body :=
    .rule "condition_logical"

/-- `condition_stream_stage` -/
def production121 : Rule where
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

/-- `condition_equality_tail` -/
def production122 : Rule where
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

/-- `condition_conjunction_tail` -/
def production123 : Rule where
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

/-- `condition_logical_tail` -/
def production124 : Rule where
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

/-- `test_pattern` -/
def production125 : Rule where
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

/-- `pattern` -/
def production126 : Rule where
  section_ := .patterns
  name := "pattern"
  body :=
    .seq [
      .rule "alias_pattern",
      .star (
        .seq [
          .term ⟨.tag .pipe, false⟩,
          .rule "alias_pattern"
        ])
    ]

/-- `alias_pattern` -/
def production127 : Rule where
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

/-- `typed_pattern` -/
def production128 : Rule where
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

/-- `primary_pattern` -/
def production129 : Rule where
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

/-- `list_pattern` -/
def production130 : Rule where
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

/-- `list_rest` -/
def production131 : Rule where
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

/-- `record_pattern` -/
def production132 : Rule where
  section_ := .patterns
  name := "record_pattern"
  body :=
    .seq [
      .term ⟨.tag .lBrace, false⟩,
      .list true false (
        .rule "record_pattern_field"),
      .term ⟨.tag .rBrace, false⟩
    ]

/-- `record_pattern_field` -/
def production133 : Rule where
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

/-- `condition_primary_pattern` -/
def production134 : Rule where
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

/-- `condition_payload` -/
def production135 : Rule where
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

/-- `condition_test_pattern` -/
def production136 : Rule where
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

/-- `type_expr` -/
def production137 : Rule where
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
      ]
    ]

/-- `callable_type` -/
def production138 : Rule where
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

/-- `builtin_type` -/
def production139 : Rule where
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

/-- `named_type` -/
def production140 : Rule where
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

/-- `type_arguments` -/
def production141 : Rule where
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

/-- `run_statement` -/
def production142 : Rule where
  section_ := .commands
  name := "run_statement"
  body :=
    .seq [
      .rule "run_form",
      .opt (
        .term ⟨.tag .question, false⟩),
      .star (
        .seq [
          .term ⟨.tag .pipeGt, false⟩,
          .rule "pipe_stage"
        ])
    ]

/-- `named_command` -/
def production143 : Rule where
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

/-- `print_statement` -/
def production144 : Rule where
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

/-- `env_assignment` -/
def production145 : Rule where
  section_ := .commands
  name := "env_assignment"
  body :=
    .seq [
      .term ⟨.tag .ident, false⟩,
      .term ⟨.tag .equals, false⟩,
      .rule "command_argument"
    ]

/-- `command_argument` -/
def production146 : Rule where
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

/-- `call_argument_chain` -/
def production147 : Rule where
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

/-- `codec_schema_argument` -/
def production148 : Rule where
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

/-- `glued_postfix` -/
def production149 : Rule where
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

/-- `word` -/
def production150 : Rule where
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

/-- `dollar_name` -/
def production151 : Rule where
  section_ := .commands
  name := "dollar_name"
  body :=
    .seq [
      .term ⟨.tag .dollarIdent, false⟩,
      .star (
        .rule "dollar_suffix")
    ]

/-- `dollar_suffix` -/
def production152 : Rule where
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

/-- `run_form` -/
def production153 : Rule where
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

/-- `run_end` -/
def production154 : Rule where
  section_ := .commands
  name := "run_end"
  body :=
    .peek [[⟨.tag .newline, false⟩], [⟨.tag .semicolon, false⟩], [⟨.tag .rBrace, false⟩], [⟨.tag .question, false⟩], [⟨.tag .lBrace, false⟩], [⟨.tag .pipeGt, false⟩], [⟨.groupedEnd false, false⟩]]

/-- `run_segment` -/
def production155 : Rule where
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
        .not [[⟨.tag .dot, true⟩]]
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

/-- `run_options` -/
def production156 : Rule where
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

/-- `timeout_option` -/
def production157 : Rule where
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

/-- `cpumax_option` -/
def production158 : Rule where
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

/-- `accept_option` -/
def production159 : Rule where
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

/-- `run_member` -/
def production160 : Rule where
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

/-- `run_option_value` -/
def production161 : Rule where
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

/-- `run_argument` -/
def production162 : Rule where
  section_ := .commands
  name := "run_argument"
  body :=
    .seq [
      .not [[⟨.tag .lBrace, false⟩], [⟨.tag .gt, false⟩], [⟨.tag .gtGt, false⟩], [⟨.tag .lt, false⟩], [⟨.tag .errorGt, false⟩], [⟨.tag .errorGtGt, false⟩], [⟨.word "2", false⟩, ⟨.tag .gt, true⟩], [⟨.word "2", false⟩, ⟨.tag .gtGt, true⟩]],
      .rule "command_argument"
    ]

/-- `redirection` -/
def production163 : Rule where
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

/-- The productions, in the order of `src/syntax/grammar/productions.rs`. -/
def productions : List Rule := [
  production0, production1, production2, production3, production4, production5, production6, production7,
  production8, production9, production10, production11, production12, production13, production14, production15,
  production16, production17, production18, production19, production20, production21, production22, production23,
  production24, production25, production26, production27, production28, production29, production30, production31,
  production32, production33, production34, production35, production36, production37, production38, production39,
  production40, production41, production42, production43, production44, production45, production46, production47,
  production48, production49, production50, production51, production52, production53, production54, production55,
  production56, production57, production58, production59, production60, production61, production62, production63,
  production64, production65, production66, production67, production68, production69, production70, production71,
  production72, production73, production74, production75, production76, production77, production78, production79,
  production80, production81, production82, production83, production84, production85, production86, production87,
  production88, production89, production90, production91, production92, production93, production94, production95,
  production96, production97, production98, production99, production100, production101, production102, production103,
  production104, production105, production106, production107, production108, production109, production110, production111,
  production112, production113, production114, production115, production116, production117, production118, production119,
  production120, production121, production122, production123, production124, production125, production126, production127,
  production128, production129, production130, production131, production132, production133, production134, production135,
  production136, production137, production138, production139, production140, production141, production142, production143,
  production144, production145, production146, production147, production148, production149, production150, production151,
  production152, production153, production154, production155, production156, production157, production158, production159,
  production160, production161, production162, production163
]

/-- The XSH grammar. -/
def grammar : Grammar where
  rules := productions
  start := startRule

end Xsh.Syntax.Grammar
