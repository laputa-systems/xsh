//! The productions of the XSH grammar, generated from
//! `formal/Xsh/Syntax/Grammar/Productions.lean` by
//! `formal/scripts/ExportGrammar.lean`. Do not edit: change the Lean
//! definition and run the script.

use super::{Class, Item, NameStatementForm, Rule, Section, Term};
use crate::syntax::token::{Keyword, TokenTag};

const fn term(class: Class, glued: bool) -> Term {
    Term { class, glued }
}

/// The productions, in the order of the Lean definition.
pub(super) fn rules() -> Vec<Rule> {
    vec![
        Rule { section: Section::Programs, name: "program", body: r0_program() },
        Rule { section: Section::Programs, name: "statements", body: r1_statements() },
        Rule { section: Section::Programs, name: "separator", body: r2_separator() },
        Rule { section: Section::Programs, name: "block", body: r3_block() },
        Rule { section: Section::Programs, name: "block_parameters", body: r4_block_parameters() },
        Rule { section: Section::Programs, name: "top_level_declaration", body: r5_top_level_declaration() },
        Rule { section: Section::Programs, name: "compound_statement", body: r6_compound_statement() },
        Rule { section: Section::Programs, name: "simple_statement", body: r7_simple_statement() },
        Rule { section: Section::Declarations, name: "use_statement", body: r8_use_statement() },
        Rule { section: Section::Declarations, name: "binding", body: r9_binding() },
        Rule { section: Section::Declarations, name: "var_without_value", body: r10_var_without_value() },
        Rule { section: Section::Declarations, name: "binding_rest", body: r11_binding_rest() },
        Rule { section: Section::Declarations, name: "binding_target", body: r12_binding_target() },
        Rule { section: Section::Declarations, name: "destructure_field", body: r13_destructure_field() },
        Rule { section: Section::Declarations, name: "type_declaration", body: r14_type_declaration() },
        Rule { section: Section::Declarations, name: "int_bounds", body: r15_int_bounds() },
        Rule { section: Section::Declarations, name: "int_bound", body: r16_int_bound() },
        Rule { section: Section::Declarations, name: "nominal_type_declaration", body: r17_nominal_type_declaration() },
        Rule { section: Section::Declarations, name: "record_schema", body: r18_record_schema() },
        Rule { section: Section::Declarations, name: "schema_field", body: r19_schema_field() },
        Rule { section: Section::Declarations, name: "module_contract", body: r20_module_contract() },
        Rule { section: Section::Declarations, name: "contract_entry", body: r21_contract_entry() },
        Rule { section: Section::Declarations, name: "enum_declaration", body: r22_enum_declaration() },
        Rule { section: Section::Declarations, name: "error_declaration", body: r23_error_declaration() },
        Rule { section: Section::Declarations, name: "error_variant", body: r24_error_variant() },
        Rule { section: Section::Declarations, name: "proc_declaration", body: r25_proc_declaration() },
        Rule { section: Section::Declarations, name: "pure_declaration", body: r26_pure_declaration() },
        Rule { section: Section::Declarations, name: "stream_declaration", body: r27_stream_declaration() },
        Rule { section: Section::Declarations, name: "cli_entry", body: r28_cli_entry() },
        Rule { section: Section::Declarations, name: "test_declaration", body: r29_test_declaration() },
        Rule { section: Section::Declarations, name: "inferred_parameters", body: r30_inferred_parameters() },
        Rule { section: Section::Declarations, name: "parameters", body: r31_parameters() },
        Rule { section: Section::Declarations, name: "parameter", body: r32_parameter() },
        Rule { section: Section::Declarations, name: "declared_parameter", body: r33_declared_parameter() },
        Rule { section: Section::Declarations, name: "declared_parameters", body: r34_declared_parameters() },
        Rule { section: Section::Declarations, name: "effects", body: r35_effects() },
        Rule { section: Section::Declarations, name: "signal_hook", body: r36_signal_hook() },
        Rule { section: Section::Statements, name: "assignment", body: r37_assignment() },
        Rule { section: Section::Statements, name: "postfix_guard", body: r38_postfix_guard() },
        Rule { section: Section::Statements, name: "if_guard", body: r39_if_guard() },
        Rule { section: Section::Statements, name: "guarded_value", body: r40_guarded_value() },
        Rule { section: Section::Statements, name: "return_statement", body: r41_return_statement() },
        Rule { section: Section::Statements, name: "yield_statement", body: r42_yield_statement() },
        Rule { section: Section::Statements, name: "break_statement", body: r43_break_statement() },
        Rule { section: Section::Statements, name: "exit_statement", body: r44_exit_statement() },
        Rule { section: Section::Statements, name: "fail_statement", body: r45_fail_statement() },
        Rule { section: Section::Statements, name: "wait_until_statement", body: r46_wait_until_statement() },
        Rule { section: Section::Statements, name: "continue_statement", body: r47_continue_statement() },
        Rule { section: Section::Statements, name: "defer_statement", body: r48_defer_statement() },
        Rule { section: Section::Statements, name: "assert_statement", body: r49_assert_statement() },
        Rule { section: Section::Statements, name: "expression_statement", body: r50_expression_statement() },
        Rule { section: Section::Statements, name: "guarded_expression_statement", body: r51_guarded_expression_statement() },
        Rule { section: Section::Statements, name: "if_statement", body: r52_if_statement() },
        Rule { section: Section::Statements, name: "condition", body: r53_condition() },
        Rule { section: Section::Statements, name: "while_statement", body: r54_while_statement() },
        Rule { section: Section::Statements, name: "for_statement", body: r55_for_statement() },
        Rule { section: Section::Statements, name: "loop_target", body: r56_loop_target() },
        Rule { section: Section::Statements, name: "loop_statement", body: r57_loop_statement() },
        Rule { section: Section::Statements, name: "without_statement", body: r58_without_statement() },
        Rule { section: Section::Statements, name: "atomically_statement", body: r59_atomically_statement() },
        Rule { section: Section::Statements, name: "match_statement", body: r60_match_statement() },
        Rule { section: Section::Statements, name: "arm_head", body: r61_arm_head() },
        Rule { section: Section::Statements, name: "else_arm_head", body: r62_else_arm_head() },
        Rule { section: Section::Statements, name: "arm_body", body: r63_arm_body() },
        Rule { section: Section::Statements, name: "arm_statement", body: r64_arm_statement() },
        Rule { section: Section::Statements, name: "guard_statement", body: r65_guard_statement() },
        Rule { section: Section::Statements, name: "guard_condition", body: r66_guard_condition() },
        Rule { section: Section::Expressions, name: "expression_value", body: r67_expression_value() },
        Rule { section: Section::Expressions, name: "expression_or_run", body: r68_expression_or_run() },
        Rule { section: Section::Expressions, name: "expression", body: r69_expression() },
        Rule { section: Section::Expressions, name: "logical", body: r70_logical() },
        Rule { section: Section::Expressions, name: "conjunction", body: r71_conjunction() },
        Rule { section: Section::Expressions, name: "equality", body: r72_equality() },
        Rule { section: Section::Expressions, name: "pipe_stage", body: r73_pipe_stage() },
        Rule { section: Section::Expressions, name: "value_stage", body: r74_value_stage() },
        Rule { section: Section::Expressions, name: "stage_expression", body: r75_stage_expression() },
        Rule { section: Section::Expressions, name: "stream_stage", body: r76_stream_stage() },
        Rule { section: Section::Expressions, name: "equality_tail", body: r77_equality_tail() },
        Rule { section: Section::Expressions, name: "conjunction_tail", body: r78_conjunction_tail() },
        Rule { section: Section::Expressions, name: "logical_tail", body: r79_logical_tail() },
        Rule { section: Section::Expressions, name: "equality_operand", body: r80_equality_operand() },
        Rule { section: Section::Expressions, name: "ordering", body: r81_ordering() },
        Rule { section: Section::Expressions, name: "membership", body: r82_membership() },
        Rule { section: Section::Expressions, name: "additive", body: r83_additive() },
        Rule { section: Section::Expressions, name: "multiplicative", body: r84_multiplicative() },
        Rule { section: Section::Expressions, name: "conversion", body: r85_conversion() },
        Rule { section: Section::Expressions, name: "conversion_tail", body: r86_conversion_tail() },
        Rule { section: Section::Expressions, name: "unary", body: r87_unary() },
        Rule { section: Section::Expressions, name: "postfix", body: r88_postfix() },
        Rule { section: Section::Expressions, name: "member_access", body: r89_member_access() },
        Rule { section: Section::Expressions, name: "index", body: r90_index() },
        Rule { section: Section::Expressions, name: "call_arguments", body: r91_call_arguments() },
        Rule { section: Section::Expressions, name: "argument", body: r92_argument() },
        Rule { section: Section::Expressions, name: "expression_item", body: r93_expression_item() },
        Rule { section: Section::Expressions, name: "primary", body: r94_primary() },
        Rule { section: Section::Expressions, name: "contextual_name", body: r95_contextual_name() },
        Rule { section: Section::Expressions, name: "binding_name", body: r96_binding_name() },
        Rule { section: Section::Expressions, name: "contextual_name_use", body: r97_contextual_name_use() },
        Rule { section: Section::Expressions, name: "codec_schema_call", body: r98_codec_schema_call() },
        Rule { section: Section::Expressions, name: "literal", body: r99_literal() },
        Rule { section: Section::Expressions, name: "list_literal", body: r100_list_literal() },
        Rule { section: Section::Expressions, name: "comprehension", body: r101_comprehension() },
        Rule { section: Section::Expressions, name: "record_literal", body: r102_record_literal() },
        Rule { section: Section::Expressions, name: "record_field", body: r103_record_field() },
        Rule { section: Section::Expressions, name: "map_comprehension", body: r104_map_comprehension() },
        Rule { section: Section::Expressions, name: "if_expression", body: r105_if_expression() },
        Rule { section: Section::Expressions, name: "match_expression", body: r106_match_expression() },
        Rule { section: Section::Expressions, name: "match_expression_arm", body: r107_match_expression_arm() },
        Rule { section: Section::Expressions, name: "arm_value", body: r108_arm_value() },
        Rule { section: Section::Expressions, name: "record_expression", body: r109_record_expression() },
        Rule { section: Section::Expressions, name: "retry_expression", body: r110_retry_expression() },
        Rule { section: Section::Expressions, name: "operand", body: r111_operand() },
        Rule { section: Section::Expressions, name: "context_scope", body: r112_context_scope() },
        Rule { section: Section::Expressions, name: "within_scope", body: r113_within_scope() },
        Rule { section: Section::Expressions, name: "collect_expression", body: r114_collect_expression() },
        Rule { section: Section::Expressions, name: "head_duration", body: r115_head_duration() },
        Rule { section: Section::Expressions, name: "backoff_range", body: r116_backoff_range() },
        Rule { section: Section::Expressions, name: "tempdir_scope", body: r117_tempdir_scope() },
        Rule { section: Section::Expressions, name: "resource_scope", body: r118_resource_scope() },
        Rule { section: Section::Expressions, name: "item_expression", body: r119_item_expression() },
        Rule { section: Section::Expressions, name: "multiplicative_tail", body: r120_multiplicative_tail() },
        Rule { section: Section::Expressions, name: "additive_tail", body: r121_additive_tail() },
        Rule { section: Section::Expressions, name: "stage_end", body: r122_stage_end() },
        Rule { section: Section::Expressions, name: "condition_expression", body: r123_condition_expression() },
        Rule { section: Section::Expressions, name: "condition_logical", body: r124_condition_logical() },
        Rule { section: Section::Expressions, name: "condition_conjunction", body: r125_condition_conjunction() },
        Rule { section: Section::Expressions, name: "condition_equality", body: r126_condition_equality() },
        Rule { section: Section::Expressions, name: "condition_pipe_stage", body: r127_condition_pipe_stage() },
        Rule { section: Section::Expressions, name: "condition_value_stage", body: r128_condition_value_stage() },
        Rule { section: Section::Expressions, name: "condition_stage_expression", body: r129_condition_stage_expression() },
        Rule { section: Section::Expressions, name: "condition_stream_stage", body: r130_condition_stream_stage() },
        Rule { section: Section::Expressions, name: "condition_equality_tail", body: r131_condition_equality_tail() },
        Rule { section: Section::Expressions, name: "condition_conjunction_tail", body: r132_condition_conjunction_tail() },
        Rule { section: Section::Expressions, name: "condition_logical_tail", body: r133_condition_logical_tail() },
        Rule { section: Section::Patterns, name: "test_pattern", body: r134_test_pattern() },
        Rule { section: Section::Patterns, name: "pattern", body: r135_pattern() },
        Rule { section: Section::Patterns, name: "alias_pattern", body: r136_alias_pattern() },
        Rule { section: Section::Patterns, name: "typed_pattern", body: r137_typed_pattern() },
        Rule { section: Section::Patterns, name: "primary_pattern", body: r138_primary_pattern() },
        Rule { section: Section::Patterns, name: "list_pattern", body: r139_list_pattern() },
        Rule { section: Section::Patterns, name: "list_rest", body: r140_list_rest() },
        Rule { section: Section::Patterns, name: "record_pattern", body: r141_record_pattern() },
        Rule { section: Section::Patterns, name: "record_pattern_field", body: r142_record_pattern_field() },
        Rule { section: Section::Patterns, name: "condition_primary_pattern", body: r143_condition_primary_pattern() },
        Rule { section: Section::Patterns, name: "condition_payload", body: r144_condition_payload() },
        Rule { section: Section::Patterns, name: "condition_test_pattern", body: r145_condition_test_pattern() },
        Rule { section: Section::Types, name: "type_expr", body: r146_type_expr() },
        Rule { section: Section::Types, name: "callable_type", body: r147_callable_type() },
        Rule { section: Section::Types, name: "builtin_type", body: r148_builtin_type() },
        Rule { section: Section::Types, name: "named_type", body: r149_named_type() },
        Rule { section: Section::Types, name: "optional_type", body: r150_optional_type() },
        Rule { section: Section::Types, name: "type_arguments", body: r151_type_arguments() },
        Rule { section: Section::Types, name: "angle_builtin_type", body: r152_angle_builtin_type() },
        Rule { section: Section::Types, name: "angle_arguments", body: r153_angle_arguments() },
        Rule { section: Section::Types, name: "angle_close_two", body: r154_angle_close_two() },
        Rule { section: Section::Types, name: "square_close", body: r155_square_close() },
        Rule { section: Section::Types, name: "declared_type_expr", body: r156_declared_type_expr() },
        Rule { section: Section::Types, name: "declared_builtin_type", body: r157_declared_builtin_type() },
        Rule { section: Section::Types, name: "declared_type_arguments", body: r158_declared_type_arguments() },
        Rule { section: Section::Types, name: "declared_angle_builtin_type", body: r159_declared_angle_builtin_type() },
        Rule { section: Section::Types, name: "declared_angle_arguments", body: r160_declared_angle_arguments() },
        Rule { section: Section::Types, name: "declared_angle_close_two", body: r161_declared_angle_close_two() },
        Rule { section: Section::Types, name: "conversion_type", body: r162_conversion_type() },
        Rule { section: Section::Types, name: "conversion_callable_type", body: r163_conversion_callable_type() },
        Rule { section: Section::Commands, name: "run_statement", body: r164_run_statement() },
        Rule { section: Section::Commands, name: "named_command", body: r165_named_command() },
        Rule { section: Section::Commands, name: "print_statement", body: r166_print_statement() },
        Rule { section: Section::Commands, name: "env_assignment", body: r167_env_assignment() },
        Rule { section: Section::Commands, name: "command_argument", body: r168_command_argument() },
        Rule { section: Section::Commands, name: "call_argument_chain", body: r169_call_argument_chain() },
        Rule { section: Section::Commands, name: "codec_schema_argument", body: r170_codec_schema_argument() },
        Rule { section: Section::Commands, name: "glued_postfix", body: r171_glued_postfix() },
        Rule { section: Section::Commands, name: "word", body: r172_word() },
        Rule { section: Section::Commands, name: "dollar_name", body: r173_dollar_name() },
        Rule { section: Section::Commands, name: "dollar_suffix", body: r174_dollar_suffix() },
        Rule { section: Section::Commands, name: "run_form", body: r175_run_form() },
        Rule { section: Section::Commands, name: "run_end", body: r176_run_end() },
        Rule { section: Section::Commands, name: "run_segment", body: r177_run_segment() },
        Rule { section: Section::Commands, name: "run_options", body: r178_run_options() },
        Rule { section: Section::Commands, name: "timeout_option", body: r179_timeout_option() },
        Rule { section: Section::Commands, name: "cpumax_option", body: r180_cpumax_option() },
        Rule { section: Section::Commands, name: "accept_option", body: r181_accept_option() },
        Rule { section: Section::Commands, name: "run_member", body: r182_run_member() },
        Rule { section: Section::Commands, name: "run_option_value", body: r183_run_option_value() },
        Rule { section: Section::Commands, name: "run_argument", body: r184_run_argument() },
        Rule { section: Section::Commands, name: "redirection", body: r185_redirection() },
    ]
}

fn r0_program() -> Item {
    Item::Seq(vec![
        Item::Star(Box::new(Item::Alt(vec![
            Item::Rule("separator"),
            Item::Rule("top_level_declaration"),
            Item::Rule("compound_statement"),
            Item::Seq(vec![
                Item::Rule("simple_statement"),
                Item::Rule("separator"),
            ]),
        ]))),
        Item::Opt(Box::new(Item::Rule("simple_statement"))),
    ])
}

fn r1_statements() -> Item {
    Item::Seq(vec![
        Item::Star(Box::new(Item::Alt(vec![
            Item::Rule("separator"),
            Item::Rule("compound_statement"),
            Item::Seq(vec![
                Item::Rule("simple_statement"),
                Item::Rule("separator"),
            ]),
        ]))),
        Item::Opt(Box::new(Item::Rule("simple_statement"))),
    ])
}

fn r2_separator() -> Item {
    Item::Alt(vec![
        Item::Term(term(Class::Tag(TokenTag::Newline), false)),
        Item::Term(term(Class::Tag(TokenTag::Semicolon), false)),
    ])
}

fn r3_block() -> Item {
    Item::Seq(vec![
        Item::Term(term(Class::Tag(TokenTag::LBrace), false)),
        Item::Star(Box::new(Item::Rule("separator"))),
        Item::Opt(Box::new(Item::Rule("block_parameters"))),
        Item::Rule("statements"),
        Item::Term(term(Class::Tag(TokenTag::RBrace), false)),
    ])
}

fn r4_block_parameters() -> Item {
    Item::Seq(vec![
        Item::Term(term(Class::Tag(TokenTag::Pipe), false)),
        Item::List { item: Box::new(Item::Rule("binding_name")), lines: true, min_one: true },
        Item::Term(term(Class::Tag(TokenTag::Pipe), false)),
    ])
}

fn r5_top_level_declaration() -> Item {
    Item::Alt(vec![
        Item::Rule("test_declaration"),
        Item::Rule("cli_entry"),
    ])
}

fn r6_compound_statement() -> Item {
    Item::Alt(vec![
        Item::Rule("if_statement"),
        Item::Rule("while_statement"),
        Item::Rule("for_statement"),
        Item::Rule("loop_statement"),
        Item::Rule("match_statement"),
        Item::Rule("proc_declaration"),
        Item::Rule("pure_declaration"),
        Item::Rule("stream_declaration"),
        Item::Rule("guard_statement"),
        Item::Rule("signal_hook"),
        Item::Seq(vec![
            Item::Term(term(Class::Keyword(Keyword::Export), false)),
            Item::Alt(vec![
                Item::Rule("proc_declaration"),
                Item::Rule("pure_declaration"),
                Item::Rule("stream_declaration"),
                Item::Rule("signal_hook"),
            ]),
        ]),
        Item::Rule("without_statement"),
        Item::Rule("atomically_statement"),
    ])
}

fn r7_simple_statement() -> Item {
    Item::Alt(vec![
        Item::Rule("binding"),
        Item::Rule("assert_statement"),
        Item::Rule("return_statement"),
        Item::Rule("yield_statement"),
        Item::Rule("defer_statement"),
        Item::Rule("break_statement"),
        Item::Rule("continue_statement"),
        Item::Rule("use_statement"),
        Item::Rule("enum_declaration"),
        Item::Rule("type_declaration"),
        Item::Rule("run_statement"),
        Item::Rule("assignment"),
        Item::Rule("error_declaration"),
        Item::Rule("nominal_type_declaration"),
        Item::Seq(vec![
            Item::Term(term(Class::Keyword(Keyword::Export), false)),
            Item::Alt(vec![
                Item::Seq(vec![
                    Item::Alt(vec![
                        Item::Term(term(Class::Keyword(Keyword::Let), false)),
                        Item::Term(term(Class::Keyword(Keyword::Const), false)),
                    ]),
                    Item::Rule("binding_rest"),
                ]),
                Item::Rule("enum_declaration"),
                Item::Rule("type_declaration"),
                Item::Rule("error_declaration"),
                Item::Rule("nominal_type_declaration"),
            ]),
        ]),
        Item::Seq(vec![
            Item::Rule("context_scope"),
            Item::Opt(Box::new(Item::Term(term(Class::Tag(TokenTag::Question), false)))),
        ]),
        Item::Seq(vec![
            Item::Rule("tempdir_scope"),
            Item::Opt(Box::new(Item::Term(term(Class::Tag(TokenTag::Question), false)))),
        ]),
        Item::Seq(vec![
            Item::Rule("within_scope"),
            Item::Opt(Box::new(Item::Term(term(Class::Tag(TokenTag::Question), false)))),
        ]),
        Item::Seq(vec![
            Item::Rule("resource_scope"),
            Item::Opt(Box::new(Item::Term(term(Class::Tag(TokenTag::Question), false)))),
        ]),
        Item::Seq(vec![
            Item::Rule("named_command"),
            Item::Opt(Box::new(Item::Term(term(Class::Tag(TokenTag::Question), false)))),
        ]),
        Item::Rule("print_statement"),
        Item::Rule("expression_statement"),
        Item::Rule("guarded_expression_statement"),
        Item::Rule("exit_statement"),
        Item::Rule("fail_statement"),
        Item::Rule("wait_until_statement"),
    ])
}

fn r8_use_statement() -> Item {
    Item::Seq(vec![
        Item::Term(term(Class::Keyword(Keyword::Use), false)),
        Item::Term(term(Class::Name, false)),
        Item::Star(Box::new(Item::Seq(vec![
            Item::Term(term(Class::Tag(TokenTag::Dot), false)),
            Item::Term(term(Class::Name, false)),
        ]))),
        Item::Opt(Box::new(Item::Seq(vec![
            Item::Term(term(Class::Word("as"), false)),
            Item::Term(term(Class::Tag(TokenTag::Ident), false)),
        ]))),
    ])
}

fn r9_binding() -> Item {
    Item::Alt(vec![
        Item::Seq(vec![
            Item::Alt(vec![
                Item::Term(term(Class::Keyword(Keyword::Let), false)),
                Item::Term(term(Class::Keyword(Keyword::Const), false)),
                Item::Term(term(Class::Keyword(Keyword::Var), false)),
            ]),
            Item::Rule("binding_rest"),
        ]),
        Item::Rule("var_without_value"),
    ])
}

fn r10_var_without_value() -> Item {
    Item::Seq(vec![
        Item::Term(term(Class::Keyword(Keyword::Var), false)),
        Item::Rule("binding_name"),
        Item::Term(term(Class::Tag(TokenTag::Colon), false)),
        Item::Rule("optional_type"),
    ])
}

fn r11_binding_rest() -> Item {
    Item::Seq(vec![
        Item::Rule("binding_target"),
        Item::Opt(Box::new(Item::Seq(vec![
            Item::Term(term(Class::Tag(TokenTag::Colon), false)),
            Item::Rule("declared_type_expr"),
        ]))),
        Item::Term(term(Class::Tag(TokenTag::Equals), false)),
        Item::Rule("expression_or_run"),
    ])
}

fn r12_binding_target() -> Item {
    Item::Alt(vec![
        Item::Rule("binding_name"),
        Item::Seq(vec![
            Item::Term(term(Class::Tag(TokenTag::LBrace), false)),
            Item::List { item: Box::new(Item::Rule("destructure_field")), lines: true, min_one: false },
            Item::Term(term(Class::Tag(TokenTag::RBrace), false)),
        ]),
    ])
}

fn r13_destructure_field() -> Item {
    Item::Alt(vec![
        Item::Seq(vec![
            Item::Term(term(Class::Tag(TokenTag::Dot), false)),
            Item::Term(term(Class::Tag(TokenTag::Dot), true)),
        ]),
        Item::Term(term(Class::Tag(TokenTag::Ident), false)),
        Item::Seq(vec![
            Item::Term(term(Class::Label, false)),
            Item::Term(term(Class::Tag(TokenTag::Colon), false)),
            Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
            Item::Rule("binding_target"),
        ]),
    ])
}

fn r14_type_declaration() -> Item {
    Item::Seq(vec![
        Item::Term(term(Class::Keyword(Keyword::Type), false)),
        Item::Term(term(Class::Tag(TokenTag::Ident), false)),
        Item::Opt(Box::new(Item::Alt(vec![
            Item::Seq(vec![
                Item::Term(term(Class::Tag(TokenTag::LBracket), false)),
                Item::Term(term(Class::Tag(TokenTag::Ident), false)),
                Item::Star(Box::new(Item::Seq(vec![
                    Item::Term(term(Class::Tag(TokenTag::Comma), false)),
                    Item::Term(term(Class::Tag(TokenTag::Ident), false)),
                ]))),
                Item::Term(term(Class::Tag(TokenTag::RBracket), false)),
            ]),
            Item::Seq(vec![
                Item::Term(term(Class::Tag(TokenTag::Lt), false)),
                Item::Term(term(Class::Tag(TokenTag::Ident), false)),
                Item::Star(Box::new(Item::Seq(vec![
                    Item::Term(term(Class::Tag(TokenTag::Comma), false)),
                    Item::Term(term(Class::Tag(TokenTag::Ident), false)),
                ]))),
                Item::Term(term(Class::Tag(TokenTag::Gt), false)),
            ]),
        ]))),
        Item::Term(term(Class::Tag(TokenTag::Equals), false)),
        Item::Alt(vec![
            Item::Seq(vec![
                Item::Opt(Box::new(Item::Term(term(Class::Word("exact"), false)))),
                Item::Term(term(Class::Word("module"), false)),
                Item::Rule("module_contract"),
            ]),
            Item::Rule("record_schema"),
            Item::Seq(vec![
                Item::Rule("declared_type_expr"),
                Item::Opt(Box::new(Item::Rule("int_bounds"))),
            ]),
        ]),
    ])
}

fn r15_int_bounds() -> Item {
    Item::Seq(vec![
        Item::Term(term(Class::Word("range"), false)),
        Item::Rule("int_bound"),
        Item::Term(term(Class::Tag(TokenTag::Dot), false)),
        Item::Term(term(Class::Tag(TokenTag::Dot), true)),
        Item::Opt(Box::new(Item::Term(term(Class::Tag(TokenTag::Equals), true)))),
        Item::Rule("int_bound"),
    ])
}

fn r16_int_bound() -> Item {
    Item::Seq(vec![
        Item::Opt(Box::new(Item::Term(term(Class::Tag(TokenTag::Minus), false)))),
        Item::Term(term(Class::Tag(TokenTag::Int), false)),
    ])
}

fn r17_nominal_type_declaration() -> Item {
    Item::Seq(vec![
        Item::Term(term(Class::Word("nominal"), false)),
        Item::Rule("type_declaration"),
    ])
}

fn r18_record_schema() -> Item {
    Item::Seq(vec![
        Item::Term(term(Class::Tag(TokenTag::LBrace), false)),
        Item::List { item: Box::new(Item::Rule("schema_field")), lines: true, min_one: false },
        Item::Term(term(Class::Tag(TokenTag::RBrace), false)),
    ])
}

fn r19_schema_field() -> Item {
    Item::Seq(vec![
        Item::Term(term(Class::Label, false)),
        Item::Term(term(Class::Tag(TokenTag::Colon), false)),
        Item::Rule("type_expr"),
        Item::Opt(Box::new(Item::Seq(vec![
            Item::Term(term(Class::Tag(TokenTag::Equals), false)),
            Item::Rule("expression"),
        ]))),
    ])
}

fn r20_module_contract() -> Item {
    Item::Seq(vec![
        Item::Term(term(Class::Tag(TokenTag::LBrace), false)),
        Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
        Item::Star(Box::new(Item::Seq(vec![
            Item::Rule("contract_entry"),
            Item::Star(Box::new(Item::Rule("separator"))),
            Item::Opt(Box::new(Item::Seq(vec![
                Item::Term(term(Class::Tag(TokenTag::Comma), false)),
                Item::Star(Box::new(Item::Rule("separator"))),
            ]))),
        ]))),
        Item::Term(term(Class::Tag(TokenTag::RBrace), false)),
    ])
}

fn r21_contract_entry() -> Item {
    Item::Seq(vec![
        Item::Term(term(Class::Keyword(Keyword::Export), false)),
        Item::Opt(Box::new(Item::Term(term(Class::Word("optional"), false)))),
        Item::Alt(vec![
            Item::Seq(vec![
                Item::Term(term(Class::Keyword(Keyword::Proc), false)),
                Item::Term(term(Class::Name, false)),
                Item::Seq(vec![
                    Item::Term(term(Class::Tag(TokenTag::LParen), false)),
                    Item::Rule("parameters"),
                    Item::Term(term(Class::Tag(TokenTag::RParen), false)),
                ]),
                Item::Opt(Box::new(Item::Rule("effects"))),
                Item::Opt(Box::new(Item::Seq(vec![
                    Item::Term(term(Class::Tag(TokenTag::Arrow), false)),
                    Item::Rule("type_expr"),
                ]))),
            ]),
            Item::Seq(vec![
                Item::Term(term(Class::Keyword(Keyword::Pure), false)),
                Item::Term(term(Class::Tag(TokenTag::Ident), false)),
                Item::Seq(vec![
                    Item::Term(term(Class::Tag(TokenTag::LParen), false)),
                    Item::Rule("parameters"),
                    Item::Term(term(Class::Tag(TokenTag::RParen), false)),
                ]),
                Item::Seq(vec![
                    Item::Term(term(Class::Tag(TokenTag::Arrow), false)),
                    Item::Rule("type_expr"),
                ]),
            ]),
            Item::Seq(vec![
                Item::Opt(Box::new(Item::Term(term(Class::Keyword(Keyword::Let), false)))),
                Item::Term(term(Class::Tag(TokenTag::Ident), false)),
                Item::Seq(vec![
                    Item::Term(term(Class::Tag(TokenTag::Colon), false)),
                    Item::Rule("type_expr"),
                ]),
            ]),
        ]),
    ])
}

fn r22_enum_declaration() -> Item {
    Item::Seq(vec![
        Item::Term(term(Class::Keyword(Keyword::Enum), false)),
        Item::Term(term(Class::Tag(TokenTag::Ident), false)),
        Item::Alt(vec![
            Item::Seq(vec![
                Item::Term(term(Class::Tag(TokenTag::LBrace), false)),
                Item::List { item: Box::new(Item::Seq(vec![
                        Item::Term(term(Class::Tag(TokenTag::Ident), false)),
                        Item::Opt(Box::new(Item::Seq(vec![
                            Item::Term(term(Class::Tag(TokenTag::LParen), false)),
                            Item::List { item: Box::new(Item::Rule("type_expr")), lines: true, min_one: false },
                            Item::Term(term(Class::Tag(TokenTag::RParen), false)),
                        ]))),
                    ])), lines: true, min_one: true },
                Item::Term(term(Class::Tag(TokenTag::RBrace), false)),
            ]),
            Item::Seq(vec![
                Item::Term(term(Class::Tag(TokenTag::Colon), false)),
                Item::Term(term(Class::Word("Str"), false)),
                Item::Term(term(Class::Tag(TokenTag::LBrace), false)),
                Item::List { item: Box::new(Item::Seq(vec![
                        Item::Term(term(Class::Tag(TokenTag::Ident), false)),
                        Item::Term(term(Class::Tag(TokenTag::Equals), false)),
                        Item::Rule("expression"),
                    ])), lines: true, min_one: true },
                Item::Term(term(Class::Tag(TokenTag::RBrace), false)),
            ]),
        ]),
    ])
}

fn r23_error_declaration() -> Item {
    Item::Seq(vec![
        Item::Term(term(Class::Word("error"), false)),
        Item::Term(term(Class::Tag(TokenTag::Ident), false)),
        Item::Term(term(Class::Tag(TokenTag::Equals), false)),
        Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
        Item::Opt(Box::new(Item::Seq(vec![
            Item::Term(term(Class::Tag(TokenTag::Pipe), false)),
            Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
        ]))),
        Item::Rule("error_variant"),
        Item::Star(Box::new(Item::Seq(vec![
            Item::Term(term(Class::Tag(TokenTag::Pipe), false)),
            Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
            Item::Rule("error_variant"),
        ]))),
    ])
}

fn r24_error_variant() -> Item {
    Item::Seq(vec![
        Item::Term(term(Class::Name, false)),
        Item::Opt(Box::new(Item::Seq(vec![
            Item::Term(term(Class::Tag(TokenTag::LParen), false)),
            Item::List { item: Box::new(Item::Seq(vec![
                    Item::Term(term(Class::Label, false)),
                    Item::Seq(vec![
                        Item::Term(term(Class::Tag(TokenTag::Colon), false)),
                        Item::Rule("type_expr"),
                    ]),
                ])), lines: true, min_one: false },
            Item::Term(term(Class::Tag(TokenTag::RParen), false)),
        ]))),
        Item::Opt(Box::new(Item::Seq(vec![
            Item::Term(term(Class::Tag(TokenTag::Colon), false)),
            Item::Term(term(Class::Tag(TokenTag::Ident), false)),
            Item::Star(Box::new(Item::Seq(vec![
                Item::Term(term(Class::Tag(TokenTag::Comma), false)),
                Item::Term(term(Class::Tag(TokenTag::Ident), false)),
            ]))),
        ]))),
    ])
}

fn r25_proc_declaration() -> Item {
    Item::Seq(vec![
        Item::Term(term(Class::Keyword(Keyword::Proc), false)),
        Item::Term(term(Class::Name, false)),
        Item::Seq(vec![
            Item::Term(term(Class::Tag(TokenTag::LParen), false)),
            Item::Rule("inferred_parameters"),
            Item::Term(term(Class::Tag(TokenTag::RParen), false)),
        ]),
        Item::Opt(Box::new(Item::Rule("effects"))),
        Item::Opt(Box::new(Item::Seq(vec![
            Item::Term(term(Class::Tag(TokenTag::Arrow), false)),
            Item::Rule("declared_type_expr"),
        ]))),
        Item::Rule("block"),
    ])
}

fn r26_pure_declaration() -> Item {
    Item::Seq(vec![
        Item::Term(term(Class::Keyword(Keyword::Pure), false)),
        Item::Term(term(Class::Tag(TokenTag::Ident), false)),
        Item::Seq(vec![
            Item::Term(term(Class::Tag(TokenTag::LParen), false)),
            Item::Rule("inferred_parameters"),
            Item::Term(term(Class::Tag(TokenTag::RParen), false)),
        ]),
        Item::Opt(Box::new(Item::Seq(vec![
            Item::Term(term(Class::Tag(TokenTag::Arrow), false)),
            Item::Rule("declared_type_expr"),
        ]))),
        Item::Rule("block"),
    ])
}

fn r27_stream_declaration() -> Item {
    Item::Seq(vec![
        Item::Term(term(Class::Keyword(Keyword::Stream), false)),
        Item::Term(term(Class::Tag(TokenTag::Ident), false)),
        Item::Seq(vec![
            Item::Term(term(Class::Tag(TokenTag::LParen), false)),
            Item::Rule("inferred_parameters"),
            Item::Term(term(Class::Tag(TokenTag::RParen), false)),
        ]),
        Item::Opt(Box::new(Item::Rule("effects"))),
        Item::Opt(Box::new(Item::Seq(vec![
            Item::Term(term(Class::Tag(TokenTag::Arrow), false)),
            Item::Rule("declared_type_expr"),
        ]))),
        Item::Rule("block"),
    ])
}

fn r28_cli_entry() -> Item {
    Item::Seq(vec![
        Item::Term(term(Class::Word("cli"), false)),
        Item::Term(term(Class::Word("main"), false)),
        Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Ident), false)))),
        Item::Seq(vec![
            Item::Term(term(Class::Tag(TokenTag::LParen), false)),
            Item::Rule("declared_parameters"),
            Item::Term(term(Class::Tag(TokenTag::RParen), false)),
        ]),
        Item::Opt(Box::new(Item::Rule("effects"))),
        Item::Opt(Box::new(Item::Seq(vec![
            Item::Term(term(Class::Tag(TokenTag::Arrow), false)),
            Item::Rule("declared_type_expr"),
        ]))),
        Item::Opt(Box::new(Item::Seq(vec![
            Item::Term(term(Class::Keyword(Keyword::With), false)),
            Item::Rule("condition_expression"),
        ]))),
        Item::Rule("block"),
    ])
}

fn r29_test_declaration() -> Item {
    Item::Seq(vec![
        Item::Term(term(Class::Word("test"), false)),
        Item::Term(term(Class::Tag(TokenTag::Ident), false)),
        Item::Opt(Box::new(Item::Rule("effects"))),
        Item::Term(term(Class::Tag(TokenTag::LBrace), false)),
        Item::Star(Box::new(Item::Rule("separator"))),
        Item::Opt(Box::new(Item::Seq(vec![
            Item::Term(term(Class::Tag(TokenTag::Pipe), false)),
            Item::Seq(vec![
                Item::Term(term(Class::Tag(TokenTag::Ident), false)),
                Item::Opt(Box::new(Item::Term(term(Class::Tag(TokenTag::Comma), false)))),
            ]),
            Item::Term(term(Class::Tag(TokenTag::Pipe), false)),
        ]))),
        Item::Rule("statements"),
        Item::Term(term(Class::Tag(TokenTag::RBrace), false)),
    ])
}

fn r30_inferred_parameters() -> Item {
    Item::List { item: Box::new(Item::Alt(vec![
            Item::Rule("declared_parameter"),
            Item::Seq(vec![
                Item::Opt(Box::new(Item::Seq(vec![
                    Item::Term(term(Class::Tag(TokenTag::Dot), false)),
                    Item::Term(term(Class::Tag(TokenTag::Dot), true)),
                    Item::Term(term(Class::Tag(TokenTag::Dot), true)),
                ]))),
                Item::Rule("binding_name"),
                Item::Peek(vec![vec![term(Class::Tag(TokenTag::Comma), false)], vec![term(Class::Tag(TokenTag::RParen), false)]]),
            ]),
        ])), lines: true, min_one: false }
}

fn r31_parameters() -> Item {
    Item::List { item: Box::new(Item::Rule("parameter")), lines: true, min_one: false }
}

fn r32_parameter() -> Item {
    Item::Alt(vec![
        Item::Seq(vec![
            Item::Rule("binding_name"),
            Item::Seq(vec![
                Item::Term(term(Class::Tag(TokenTag::Colon), false)),
                Item::Rule("type_expr"),
            ]),
            Item::Opt(Box::new(Item::Seq(vec![
                Item::Term(term(Class::Tag(TokenTag::Equals), false)),
                Item::Rule("expression"),
            ]))),
        ]),
        Item::Seq(vec![
            Item::Rule("binding_name"),
            Item::Term(term(Class::Tag(TokenTag::Equals), false)),
            Item::Rule("expression"),
        ]),
        Item::Seq(vec![
            Item::Seq(vec![
                Item::Term(term(Class::Tag(TokenTag::Dot), false)),
                Item::Term(term(Class::Tag(TokenTag::Dot), true)),
                Item::Term(term(Class::Tag(TokenTag::Dot), true)),
            ]),
            Item::Rule("binding_name"),
            Item::Seq(vec![
                Item::Term(term(Class::Tag(TokenTag::Colon), false)),
                Item::Rule("type_expr"),
            ]),
        ]),
    ])
}

fn r33_declared_parameter() -> Item {
    Item::Alt(vec![
        Item::Seq(vec![
            Item::Rule("binding_name"),
            Item::Seq(vec![
                Item::Term(term(Class::Tag(TokenTag::Colon), false)),
                Item::Rule("declared_type_expr"),
            ]),
            Item::Opt(Box::new(Item::Seq(vec![
                Item::Term(term(Class::Tag(TokenTag::Equals), false)),
                Item::Rule("expression"),
            ]))),
        ]),
        Item::Seq(vec![
            Item::Rule("binding_name"),
            Item::Term(term(Class::Tag(TokenTag::Equals), false)),
            Item::Rule("expression"),
        ]),
        Item::Seq(vec![
            Item::Seq(vec![
                Item::Term(term(Class::Tag(TokenTag::Dot), false)),
                Item::Term(term(Class::Tag(TokenTag::Dot), true)),
                Item::Term(term(Class::Tag(TokenTag::Dot), true)),
            ]),
            Item::Rule("binding_name"),
            Item::Seq(vec![
                Item::Term(term(Class::Tag(TokenTag::Colon), false)),
                Item::Rule("declared_type_expr"),
            ]),
        ]),
    ])
}

fn r34_declared_parameters() -> Item {
    Item::List { item: Box::new(Item::Rule("declared_parameter")), lines: true, min_one: false }
}

fn r35_effects() -> Item {
    Item::Seq(vec![
        Item::Term(term(Class::Tag(TokenTag::LBracket), false)),
        Item::List { item: Box::new(Item::Alt(vec![
                Item::Term(term(Class::Word("fs"), false)),
                Item::Term(term(Class::Word("net"), false)),
                Item::Term(term(Class::Word("process"), false)),
                Item::Term(term(Class::Word("env"), false)),
                Item::Term(term(Class::Word("time"), false)),
                Item::Term(term(Class::Word("error"), false)),
                Item::Term(term(Class::Word("io"), false)),
            ])), lines: true, min_one: false },
        Item::Term(term(Class::Tag(TokenTag::RBracket), false)),
    ])
}

fn r36_signal_hook() -> Item {
    Item::Seq(vec![
        Item::Term(term(Class::Word("on"), false)),
        Item::Alt(vec![
            Item::Term(term(Class::Name, false)),
            Item::Term(term(Class::Tag(TokenTag::Int), false)),
        ]),
        Item::Star(Box::new(Item::Seq(vec![
            Item::Term(term(Class::Tag(TokenTag::Minus), false)),
            Item::Term(term(Class::Tag(TokenTag::Minus), true)),
            Item::Alt(vec![
                Item::Term(term(Class::Word("pre-cancel"), true)),
            ]),
            Item::Term(term(Class::Tag(TokenTag::Equals), true)),
            Item::Term(term(Class::Tag(TokenTag::Duration), true)),
        ]))),
        Item::Rule("effects"),
        Item::Rule("block"),
    ])
}

fn r37_assignment() -> Item {
    Item::Alt(vec![
        Item::Seq(vec![
            Item::Term(term(Class::Tag(TokenTag::Ident), false)),
            Item::Star(Box::new(Item::Alt(vec![
                Item::Seq(vec![
                    Item::Term(term(Class::Tag(TokenTag::Dot), false)),
                    Item::Term(term(Class::Member, false)),
                ]),
                Item::Seq(vec![
                    Item::Term(term(Class::Tag(TokenTag::LBracket), false)),
                    Item::Rule("expression"),
                    Item::Term(term(Class::Tag(TokenTag::RBracket), false)),
                ]),
            ]))),
            Item::Alt(vec![
                Item::Term(term(Class::Tag(TokenTag::Equals), false)),
                Item::Seq(vec![
                    Item::Alt(vec![
                        Item::Term(term(Class::Tag(TokenTag::Plus), false)),
                        Item::Term(term(Class::Tag(TokenTag::Minus), false)),
                        Item::Term(term(Class::Tag(TokenTag::Star), false)),
                        Item::Term(term(Class::Tag(TokenTag::Slash), false)),
                        Item::Term(term(Class::Tag(TokenTag::Percent), false)),
                    ]),
                    Item::Term(term(Class::Tag(TokenTag::Equals), true)),
                ]),
            ]),
            Item::Rule("guarded_value"),
        ]),
        Item::Seq(vec![
            Item::Rule("contextual_name"),
            Item::Alt(vec![
                Item::Term(term(Class::Tag(TokenTag::Equals), false)),
                Item::Seq(vec![
                    Item::Alt(vec![
                        Item::Term(term(Class::Tag(TokenTag::Plus), false)),
                        Item::Term(term(Class::Tag(TokenTag::Minus), false)),
                        Item::Term(term(Class::Tag(TokenTag::Star), false)),
                        Item::Term(term(Class::Tag(TokenTag::Slash), false)),
                        Item::Term(term(Class::Tag(TokenTag::Percent), false)),
                    ]),
                    Item::Term(term(Class::Tag(TokenTag::Equals), true)),
                ]),
            ]),
            Item::Rule("guarded_value"),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Tag(TokenTag::EnvString), false)),
            Item::Term(term(Class::Tag(TokenTag::Equals), false)),
            Item::Rule("guarded_value"),
        ]),
    ])
}

fn r38_postfix_guard() -> Item {
    Item::Seq(vec![
        Item::Alt(vec![
            Item::Term(term(Class::Keyword(Keyword::When), false)),
            Item::Term(term(Class::Keyword(Keyword::Unless), false)),
        ]),
        Item::Rule("expression"),
    ])
}

fn r39_if_guard() -> Item {
    Item::Seq(vec![
        Item::Term(term(Class::Keyword(Keyword::If), false)),
        Item::Rule("expression"),
    ])
}

fn r40_guarded_value() -> Item {
    Item::Alt(vec![
        Item::Seq(vec![
            Item::Rule("expression_value"),
            Item::Opt(Box::new(Item::Rule("postfix_guard"))),
        ]),
        Item::Seq(vec![
            Item::Rule("run_form"),
            Item::Opt(Box::new(Item::Seq(vec![
                Item::Term(term(Class::Tag(TokenTag::Question), false)),
                Item::Opt(Box::new(Item::Rule("postfix_guard"))),
            ]))),
        ]),
    ])
}

fn r41_return_statement() -> Item {
    Item::Seq(vec![
        Item::Term(term(Class::Keyword(Keyword::Return), false)),
        Item::Opt(Box::new(Item::Alt(vec![
            Item::Rule("postfix_guard"),
            Item::Rule("guarded_value"),
            Item::Seq(vec![
                Item::Rule("expression_value"),
                Item::Rule("if_guard"),
            ]),
        ]))),
    ])
}

fn r42_yield_statement() -> Item {
    Item::Seq(vec![
        Item::Term(term(Class::Keyword(Keyword::Yield), false)),
        Item::Alt(vec![
            Item::Seq(vec![
                Item::Term(term(Class::Tag(TokenTag::At), false)),
                Item::Rule("expression"),
                Item::Opt(Box::new(Item::Rule("postfix_guard"))),
            ]),
            Item::Rule("guarded_value"),
        ]),
    ])
}

fn r43_break_statement() -> Item {
    Item::Seq(vec![
        Item::Term(term(Class::Keyword(Keyword::Break), false)),
        Item::Opt(Box::new(Item::Alt(vec![
            Item::Rule("postfix_guard"),
            Item::Seq(vec![
                Item::Rule("expression"),
                Item::Opt(Box::new(Item::Alt(vec![
                    Item::Rule("postfix_guard"),
                    Item::Rule("if_guard"),
                ]))),
            ]),
        ]))),
    ])
}

fn r44_exit_statement() -> Item {
    Item::Seq(vec![
        Item::NameStatement(NameStatementForm::Command),
        Item::Seq(vec![
            Item::Term(term(Class::Word("exit"), false)),
            Item::Line(Box::new(Item::Rule("expression"))),
            Item::Opt(Box::new(Item::Alt(vec![
                Item::Rule("postfix_guard"),
                Item::Rule("if_guard"),
            ]))),
        ]),
    ])
}

fn r45_fail_statement() -> Item {
    Item::Seq(vec![
        Item::NameStatement(NameStatementForm::Command),
        Item::Seq(vec![
            Item::Term(term(Class::Word("fail"), false)),
            Item::Line(Box::new(Item::Rule("expression"))),
            Item::Opt(Box::new(Item::Alt(vec![
                Item::Rule("postfix_guard"),
                Item::Rule("if_guard"),
            ]))),
        ]),
    ])
}

fn r46_wait_until_statement() -> Item {
    Item::Seq(vec![
        Item::Term(term(Class::Keyword(Keyword::Wait), false)),
        Item::Term(term(Class::Keyword(Keyword::Until), false)),
        Item::Rule("condition_expression"),
        Item::Term(term(Class::Keyword(Keyword::Within), false)),
        Item::Rule("head_duration"),
        Item::Opt(Box::new(Item::Alt(vec![
            Item::Seq(vec![
                Item::Term(term(Class::Keyword(Keyword::Every), false)),
                Item::Rule("head_duration"),
            ]),
            Item::Seq(vec![
                Item::Term(term(Class::Keyword(Keyword::Backoff), false)),
                Item::Rule("backoff_range"),
            ]),
        ]))),
    ])
}

fn r47_continue_statement() -> Item {
    Item::Seq(vec![
        Item::Term(term(Class::Keyword(Keyword::Continue), false)),
        Item::Opt(Box::new(Item::Alt(vec![
            Item::Rule("postfix_guard"),
            Item::Rule("if_guard"),
        ]))),
    ])
}

fn r48_defer_statement() -> Item {
    Item::Seq(vec![
        Item::Alt(vec![
            Item::Term(term(Class::Keyword(Keyword::Defer), false)),
            Item::Term(term(Class::Keyword(Keyword::Errdefer), false)),
        ]),
        Item::Alt(vec![
            Item::Rule("block"),
            Item::Seq(vec![
                Item::Not(vec![vec![term(Class::Tag(TokenTag::LBrace), false)]]),
                Item::Rule("expression_or_run"),
            ]),
        ]),
    ])
}

fn r49_assert_statement() -> Item {
    Item::Seq(vec![
        Item::Term(term(Class::Keyword(Keyword::Assert), false)),
        Item::Rule("expression"),
        Item::Opt(Box::new(Item::Seq(vec![
            Item::Term(term(Class::Tag(TokenTag::Comma), false)),
            Item::Rule("expression"),
        ]))),
    ])
}

fn r50_expression_statement() -> Item {
    Item::Seq(vec![
        Item::Alt(vec![
            Item::Seq(vec![
                Item::Not(vec![vec![term(Class::Keyword(Keyword::Run), false), term(Class::Tag(TokenTag::Dot), true), term(Class::Word("status"), true)], vec![term(Class::Keyword(Keyword::Run), false), term(Class::Tag(TokenTag::Dot), true), term(Class::Word("text"), true)], vec![term(Class::Keyword(Keyword::Run), false), term(Class::Tag(TokenTag::Dot), true), term(Class::Word("bytes"), true)], vec![term(Class::Keyword(Keyword::Run), false), term(Class::Tag(TokenTag::Dot), true), term(Class::Word("capture"), true)], vec![term(Class::Keyword(Keyword::Run), false), term(Class::Tag(TokenTag::Dot), true), term(Class::Keyword(Keyword::Stream), true)], vec![term(Class::Keyword(Keyword::Run), false), term(Class::Tag(TokenTag::Dot), true), term(Class::Word("builtin"), true)]]),
                Item::Peek(vec![vec![term(Class::Keyword(Keyword::Run), false), term(Class::Tag(TokenTag::RParen), false)], vec![term(Class::Keyword(Keyword::Run), false), term(Class::Tag(TokenTag::RBracket), false)], vec![term(Class::Keyword(Keyword::Run), false), term(Class::Tag(TokenTag::RBrace), false)], vec![term(Class::Keyword(Keyword::Run), false), term(Class::Tag(TokenTag::Comma), false)], vec![term(Class::Keyword(Keyword::Run), false), term(Class::Tag(TokenTag::Semicolon), false)], vec![term(Class::Keyword(Keyword::Run), false), term(Class::Tag(TokenTag::Newline), false)], vec![term(Class::Keyword(Keyword::Run), false), term(Class::Tag(TokenTag::EqEq), false)], vec![term(Class::Keyword(Keyword::Run), false), term(Class::Tag(TokenTag::BangEq), false)], vec![term(Class::Keyword(Keyword::Run), false), term(Class::Tag(TokenTag::QuestionQuestion), false)], vec![term(Class::Keyword(Keyword::Run), false), term(Class::Tag(TokenTag::Question), false)], vec![term(Class::Keyword(Keyword::Run), false), term(Class::Tag(TokenTag::PipeGt), false)], vec![term(Class::Keyword(Keyword::Run), false), term(Class::Tag(TokenTag::Plus), false)], vec![term(Class::Keyword(Keyword::Run), false), term(Class::Tag(TokenTag::Star), false)], vec![term(Class::Keyword(Keyword::Run), false), term(Class::Tag(TokenTag::Percent), false)], vec![term(Class::Keyword(Keyword::Run), false), term(Class::Tag(TokenTag::Lt), false)], vec![term(Class::Keyword(Keyword::Run), false), term(Class::Tag(TokenTag::Gt), false)], vec![term(Class::Keyword(Keyword::Run), false), term(Class::Tag(TokenTag::Le), false)], vec![term(Class::Keyword(Keyword::Run), false), term(Class::Tag(TokenTag::Ge), false)], vec![term(Class::Keyword(Keyword::Run), false), term(Class::Keyword(Keyword::And), false)], vec![term(Class::Keyword(Keyword::Run), false), term(Class::Keyword(Keyword::Or), false)], vec![term(Class::Keyword(Keyword::Run), false), term(Class::Tag(TokenTag::Dot), true)], vec![term(Class::Keyword(Keyword::Stream), false), term(Class::Tag(TokenTag::RParen), false)], vec![term(Class::Keyword(Keyword::Stream), false), term(Class::Tag(TokenTag::RBracket), false)], vec![term(Class::Keyword(Keyword::Stream), false), term(Class::Tag(TokenTag::RBrace), false)], vec![term(Class::Keyword(Keyword::Stream), false), term(Class::Tag(TokenTag::Comma), false)], vec![term(Class::Keyword(Keyword::Stream), false), term(Class::Tag(TokenTag::Semicolon), false)], vec![term(Class::Keyword(Keyword::Stream), false), term(Class::Tag(TokenTag::Newline), false)], vec![term(Class::Keyword(Keyword::Stream), false), term(Class::Tag(TokenTag::EqEq), false)], vec![term(Class::Keyword(Keyword::Stream), false), term(Class::Tag(TokenTag::BangEq), false)], vec![term(Class::Keyword(Keyword::Stream), false), term(Class::Tag(TokenTag::QuestionQuestion), false)], vec![term(Class::Keyword(Keyword::Stream), false), term(Class::Tag(TokenTag::Question), false)], vec![term(Class::Keyword(Keyword::Stream), false), term(Class::Tag(TokenTag::PipeGt), false)], vec![term(Class::Keyword(Keyword::Stream), false), term(Class::Tag(TokenTag::Plus), false)], vec![term(Class::Keyword(Keyword::Stream), false), term(Class::Tag(TokenTag::Star), false)], vec![term(Class::Keyword(Keyword::Stream), false), term(Class::Tag(TokenTag::Percent), false)], vec![term(Class::Keyword(Keyword::Stream), false), term(Class::Tag(TokenTag::Lt), false)], vec![term(Class::Keyword(Keyword::Stream), false), term(Class::Tag(TokenTag::Gt), false)], vec![term(Class::Keyword(Keyword::Stream), false), term(Class::Tag(TokenTag::Le), false)], vec![term(Class::Keyword(Keyword::Stream), false), term(Class::Tag(TokenTag::Ge), false)], vec![term(Class::Keyword(Keyword::Stream), false), term(Class::Keyword(Keyword::And), false)], vec![term(Class::Keyword(Keyword::Stream), false), term(Class::Keyword(Keyword::Or), false)], vec![term(Class::Keyword(Keyword::Stream), false), term(Class::Tag(TokenTag::Dot), true)], vec![term(Class::Keyword(Keyword::Stream), false), term(Class::Tag(TokenTag::LBracket), true)], vec![term(Class::Keyword(Keyword::Type), false), term(Class::Tag(TokenTag::RParen), false)], vec![term(Class::Keyword(Keyword::Type), false), term(Class::Tag(TokenTag::RBracket), false)], vec![term(Class::Keyword(Keyword::Type), false), term(Class::Tag(TokenTag::RBrace), false)], vec![term(Class::Keyword(Keyword::Type), false), term(Class::Tag(TokenTag::Comma), false)], vec![term(Class::Keyword(Keyword::Type), false), term(Class::Tag(TokenTag::Semicolon), false)], vec![term(Class::Keyword(Keyword::Type), false), term(Class::Tag(TokenTag::Newline), false)], vec![term(Class::Keyword(Keyword::Type), false), term(Class::Tag(TokenTag::EqEq), false)], vec![term(Class::Keyword(Keyword::Type), false), term(Class::Tag(TokenTag::BangEq), false)], vec![term(Class::Keyword(Keyword::Type), false), term(Class::Tag(TokenTag::QuestionQuestion), false)], vec![term(Class::Keyword(Keyword::Type), false), term(Class::Tag(TokenTag::Question), false)], vec![term(Class::Keyword(Keyword::Type), false), term(Class::Tag(TokenTag::PipeGt), false)], vec![term(Class::Keyword(Keyword::Type), false), term(Class::Tag(TokenTag::Plus), false)], vec![term(Class::Keyword(Keyword::Type), false), term(Class::Tag(TokenTag::Star), false)], vec![term(Class::Keyword(Keyword::Type), false), term(Class::Tag(TokenTag::Percent), false)], vec![term(Class::Keyword(Keyword::Type), false), term(Class::Tag(TokenTag::Lt), false)], vec![term(Class::Keyword(Keyword::Type), false), term(Class::Tag(TokenTag::Gt), false)], vec![term(Class::Keyword(Keyword::Type), false), term(Class::Tag(TokenTag::Le), false)], vec![term(Class::Keyword(Keyword::Type), false), term(Class::Tag(TokenTag::Ge), false)], vec![term(Class::Keyword(Keyword::Type), false), term(Class::Keyword(Keyword::And), false)], vec![term(Class::Keyword(Keyword::Type), false), term(Class::Keyword(Keyword::Or), false)], vec![term(Class::Keyword(Keyword::Type), false), term(Class::Tag(TokenTag::Dot), true)], vec![term(Class::Keyword(Keyword::Type), false), term(Class::Tag(TokenTag::LBracket), true)], vec![term(Class::Keyword(Keyword::Match), false), term(Class::Tag(TokenTag::RParen), false)], vec![term(Class::Keyword(Keyword::Match), false), term(Class::Tag(TokenTag::RBracket), false)], vec![term(Class::Keyword(Keyword::Match), false), term(Class::Tag(TokenTag::RBrace), false)], vec![term(Class::Keyword(Keyword::Match), false), term(Class::Tag(TokenTag::Comma), false)], vec![term(Class::Keyword(Keyword::Match), false), term(Class::Tag(TokenTag::Semicolon), false)], vec![term(Class::Keyword(Keyword::Match), false), term(Class::Tag(TokenTag::Newline), false)], vec![term(Class::Keyword(Keyword::Match), false), term(Class::Tag(TokenTag::EqEq), false)], vec![term(Class::Keyword(Keyword::Match), false), term(Class::Tag(TokenTag::BangEq), false)], vec![term(Class::Keyword(Keyword::Match), false), term(Class::Tag(TokenTag::QuestionQuestion), false)], vec![term(Class::Keyword(Keyword::Match), false), term(Class::Tag(TokenTag::Question), false)], vec![term(Class::Keyword(Keyword::Match), false), term(Class::Tag(TokenTag::PipeGt), false)], vec![term(Class::Keyword(Keyword::Match), false), term(Class::Tag(TokenTag::Plus), false)], vec![term(Class::Keyword(Keyword::Match), false), term(Class::Tag(TokenTag::Star), false)], vec![term(Class::Keyword(Keyword::Match), false), term(Class::Tag(TokenTag::Percent), false)], vec![term(Class::Keyword(Keyword::Match), false), term(Class::Tag(TokenTag::Lt), false)], vec![term(Class::Keyword(Keyword::Match), false), term(Class::Tag(TokenTag::Gt), false)], vec![term(Class::Keyword(Keyword::Match), false), term(Class::Tag(TokenTag::Le), false)], vec![term(Class::Keyword(Keyword::Match), false), term(Class::Tag(TokenTag::Ge), false)], vec![term(Class::Keyword(Keyword::Match), false), term(Class::Keyword(Keyword::And), false)], vec![term(Class::Keyword(Keyword::Match), false), term(Class::Keyword(Keyword::Or), false)], vec![term(Class::Keyword(Keyword::Match), false), term(Class::Tag(TokenTag::Dot), true)], vec![term(Class::Keyword(Keyword::Match), false), term(Class::Tag(TokenTag::LBracket), true)], vec![term(Class::Keyword(Keyword::Retry), false), term(Class::Tag(TokenTag::RParen), false)], vec![term(Class::Keyword(Keyword::Retry), false), term(Class::Tag(TokenTag::RBracket), false)], vec![term(Class::Keyword(Keyword::Retry), false), term(Class::Tag(TokenTag::RBrace), false)], vec![term(Class::Keyword(Keyword::Retry), false), term(Class::Tag(TokenTag::Comma), false)], vec![term(Class::Keyword(Keyword::Retry), false), term(Class::Tag(TokenTag::Semicolon), false)], vec![term(Class::Keyword(Keyword::Retry), false), term(Class::Tag(TokenTag::Newline), false)], vec![term(Class::Keyword(Keyword::Retry), false), term(Class::Tag(TokenTag::EqEq), false)], vec![term(Class::Keyword(Keyword::Retry), false), term(Class::Tag(TokenTag::BangEq), false)], vec![term(Class::Keyword(Keyword::Retry), false), term(Class::Tag(TokenTag::QuestionQuestion), false)], vec![term(Class::Keyword(Keyword::Retry), false), term(Class::Tag(TokenTag::Question), false)], vec![term(Class::Keyword(Keyword::Retry), false), term(Class::Tag(TokenTag::PipeGt), false)], vec![term(Class::Keyword(Keyword::Retry), false), term(Class::Tag(TokenTag::Plus), false)], vec![term(Class::Keyword(Keyword::Retry), false), term(Class::Tag(TokenTag::Star), false)], vec![term(Class::Keyword(Keyword::Retry), false), term(Class::Tag(TokenTag::Percent), false)], vec![term(Class::Keyword(Keyword::Retry), false), term(Class::Tag(TokenTag::Lt), false)], vec![term(Class::Keyword(Keyword::Retry), false), term(Class::Tag(TokenTag::Gt), false)], vec![term(Class::Keyword(Keyword::Retry), false), term(Class::Tag(TokenTag::Le), false)], vec![term(Class::Keyword(Keyword::Retry), false), term(Class::Tag(TokenTag::Ge), false)], vec![term(Class::Keyword(Keyword::Retry), false), term(Class::Keyword(Keyword::And), false)], vec![term(Class::Keyword(Keyword::Retry), false), term(Class::Keyword(Keyword::Or), false)], vec![term(Class::Keyword(Keyword::Retry), false), term(Class::Tag(TokenTag::Dot), true)], vec![term(Class::Keyword(Keyword::Loop), false), term(Class::Tag(TokenTag::RParen), false)], vec![term(Class::Keyword(Keyword::Loop), false), term(Class::Tag(TokenTag::RBracket), false)], vec![term(Class::Keyword(Keyword::Loop), false), term(Class::Tag(TokenTag::RBrace), false)], vec![term(Class::Keyword(Keyword::Loop), false), term(Class::Tag(TokenTag::Comma), false)], vec![term(Class::Keyword(Keyword::Loop), false), term(Class::Tag(TokenTag::Semicolon), false)], vec![term(Class::Keyword(Keyword::Loop), false), term(Class::Tag(TokenTag::Newline), false)], vec![term(Class::Keyword(Keyword::Loop), false), term(Class::Tag(TokenTag::EqEq), false)], vec![term(Class::Keyword(Keyword::Loop), false), term(Class::Tag(TokenTag::BangEq), false)], vec![term(Class::Keyword(Keyword::Loop), false), term(Class::Tag(TokenTag::QuestionQuestion), false)], vec![term(Class::Keyword(Keyword::Loop), false), term(Class::Tag(TokenTag::Question), false)], vec![term(Class::Keyword(Keyword::Loop), false), term(Class::Tag(TokenTag::PipeGt), false)], vec![term(Class::Keyword(Keyword::Loop), false), term(Class::Tag(TokenTag::Plus), false)], vec![term(Class::Keyword(Keyword::Loop), false), term(Class::Tag(TokenTag::Star), false)], vec![term(Class::Keyword(Keyword::Loop), false), term(Class::Tag(TokenTag::Percent), false)], vec![term(Class::Keyword(Keyword::Loop), false), term(Class::Tag(TokenTag::Lt), false)], vec![term(Class::Keyword(Keyword::Loop), false), term(Class::Tag(TokenTag::Gt), false)], vec![term(Class::Keyword(Keyword::Loop), false), term(Class::Tag(TokenTag::Le), false)], vec![term(Class::Keyword(Keyword::Loop), false), term(Class::Tag(TokenTag::Ge), false)], vec![term(Class::Keyword(Keyword::Loop), false), term(Class::Keyword(Keyword::And), false)], vec![term(Class::Keyword(Keyword::Loop), false), term(Class::Keyword(Keyword::Or), false)], vec![term(Class::Keyword(Keyword::Loop), false), term(Class::Tag(TokenTag::Dot), true)], vec![term(Class::Keyword(Keyword::Loop), false), term(Class::Tag(TokenTag::LBracket), true)], vec![term(Class::Keyword(Keyword::Spawn), false), term(Class::Tag(TokenTag::RParen), false)], vec![term(Class::Keyword(Keyword::Spawn), false), term(Class::Tag(TokenTag::RBracket), false)], vec![term(Class::Keyword(Keyword::Spawn), false), term(Class::Tag(TokenTag::RBrace), false)], vec![term(Class::Keyword(Keyword::Spawn), false), term(Class::Tag(TokenTag::Comma), false)], vec![term(Class::Keyword(Keyword::Spawn), false), term(Class::Tag(TokenTag::Semicolon), false)], vec![term(Class::Keyword(Keyword::Spawn), false), term(Class::Tag(TokenTag::Newline), false)], vec![term(Class::Keyword(Keyword::Spawn), false), term(Class::Tag(TokenTag::EqEq), false)], vec![term(Class::Keyword(Keyword::Spawn), false), term(Class::Tag(TokenTag::BangEq), false)], vec![term(Class::Keyword(Keyword::Spawn), false), term(Class::Tag(TokenTag::QuestionQuestion), false)], vec![term(Class::Keyword(Keyword::Spawn), false), term(Class::Tag(TokenTag::Question), false)], vec![term(Class::Keyword(Keyword::Spawn), false), term(Class::Tag(TokenTag::PipeGt), false)], vec![term(Class::Keyword(Keyword::Spawn), false), term(Class::Tag(TokenTag::Plus), false)], vec![term(Class::Keyword(Keyword::Spawn), false), term(Class::Tag(TokenTag::Star), false)], vec![term(Class::Keyword(Keyword::Spawn), false), term(Class::Tag(TokenTag::Percent), false)], vec![term(Class::Keyword(Keyword::Spawn), false), term(Class::Tag(TokenTag::Lt), false)], vec![term(Class::Keyword(Keyword::Spawn), false), term(Class::Tag(TokenTag::Gt), false)], vec![term(Class::Keyword(Keyword::Spawn), false), term(Class::Tag(TokenTag::Le), false)], vec![term(Class::Keyword(Keyword::Spawn), false), term(Class::Tag(TokenTag::Ge), false)], vec![term(Class::Keyword(Keyword::Spawn), false), term(Class::Keyword(Keyword::And), false)], vec![term(Class::Keyword(Keyword::Spawn), false), term(Class::Keyword(Keyword::Or), false)], vec![term(Class::Keyword(Keyword::Spawn), false), term(Class::Tag(TokenTag::Dot), true)], vec![term(Class::Keyword(Keyword::Spawn), false), term(Class::Tag(TokenTag::LBracket), true)]]),
            ]),
            Item::Not(vec![vec![term(Class::Keyword(Keyword::Let), false)], vec![term(Class::Keyword(Keyword::Const), false)], vec![term(Class::Keyword(Keyword::Var), false)], vec![term(Class::Keyword(Keyword::Assert), false)], vec![term(Class::Keyword(Keyword::If), false)], vec![term(Class::Keyword(Keyword::While), false)], vec![term(Class::Keyword(Keyword::For), false)], vec![term(Class::Keyword(Keyword::Loop), false)], vec![term(Class::Keyword(Keyword::Return), false)], vec![term(Class::Keyword(Keyword::Yield), false)], vec![term(Class::Keyword(Keyword::Defer), false)], vec![term(Class::Keyword(Keyword::Errdefer), false)], vec![term(Class::Keyword(Keyword::Break), false)], vec![term(Class::Keyword(Keyword::Continue), false)], vec![term(Class::Keyword(Keyword::Match), false)], vec![term(Class::Keyword(Keyword::Proc), false)], vec![term(Class::Keyword(Keyword::Pure), false)], vec![term(Class::Keyword(Keyword::Stream), false)], vec![term(Class::Keyword(Keyword::Use), false)], vec![term(Class::Keyword(Keyword::Guard), false)], vec![term(Class::Keyword(Keyword::With), false)], vec![term(Class::Keyword(Keyword::Enum), false)], vec![term(Class::Keyword(Keyword::Type), false)], vec![term(Class::Keyword(Keyword::Export), false)], vec![term(Class::Keyword(Keyword::Run), false)], vec![term(Class::Word("test"), false), term(Class::Name, false)], vec![term(Class::Word("on"), false), term(Class::Name, false)], vec![term(Class::Word("on"), false), term(Class::Tag(TokenTag::Int), false)], vec![term(Class::Word("cli"), false), term(Class::Tag(TokenTag::Ident), false), term(Class::Tag(TokenTag::LParen), false)], vec![term(Class::Word("error"), false), term(Class::Name, false), term(Class::Tag(TokenTag::Equals), false)], vec![term(Class::Word("nominal"), false), term(Class::Keyword(Keyword::Type), false)], vec![term(Class::Word("exit"), false), term(Class::Tag(TokenTag::Question), false)], vec![term(Class::Word("fail"), false), term(Class::Tag(TokenTag::Question), false)]]),
        ]),
        Item::NameStatement(NameStatementForm::Expression),
        Item::Rule("expression"),
        Item::Opt(Box::new(Item::Term(term(Class::Tag(TokenTag::Question), false)))),
    ])
}

fn r51_guarded_expression_statement() -> Item {
    Item::Seq(vec![
        Item::Alt(vec![
            Item::Seq(vec![
                Item::Not(vec![vec![term(Class::Keyword(Keyword::Run), false), term(Class::Tag(TokenTag::Dot), true), term(Class::Word("status"), true)], vec![term(Class::Keyword(Keyword::Run), false), term(Class::Tag(TokenTag::Dot), true), term(Class::Word("text"), true)], vec![term(Class::Keyword(Keyword::Run), false), term(Class::Tag(TokenTag::Dot), true), term(Class::Word("bytes"), true)], vec![term(Class::Keyword(Keyword::Run), false), term(Class::Tag(TokenTag::Dot), true), term(Class::Word("capture"), true)], vec![term(Class::Keyword(Keyword::Run), false), term(Class::Tag(TokenTag::Dot), true), term(Class::Keyword(Keyword::Stream), true)], vec![term(Class::Keyword(Keyword::Run), false), term(Class::Tag(TokenTag::Dot), true), term(Class::Word("builtin"), true)]]),
                Item::Peek(vec![vec![term(Class::Keyword(Keyword::Run), false), term(Class::Tag(TokenTag::RParen), false)], vec![term(Class::Keyword(Keyword::Run), false), term(Class::Tag(TokenTag::RBracket), false)], vec![term(Class::Keyword(Keyword::Run), false), term(Class::Tag(TokenTag::RBrace), false)], vec![term(Class::Keyword(Keyword::Run), false), term(Class::Tag(TokenTag::Comma), false)], vec![term(Class::Keyword(Keyword::Run), false), term(Class::Tag(TokenTag::Semicolon), false)], vec![term(Class::Keyword(Keyword::Run), false), term(Class::Tag(TokenTag::Newline), false)], vec![term(Class::Keyword(Keyword::Run), false), term(Class::Tag(TokenTag::EqEq), false)], vec![term(Class::Keyword(Keyword::Run), false), term(Class::Tag(TokenTag::BangEq), false)], vec![term(Class::Keyword(Keyword::Run), false), term(Class::Tag(TokenTag::QuestionQuestion), false)], vec![term(Class::Keyword(Keyword::Run), false), term(Class::Tag(TokenTag::Question), false)], vec![term(Class::Keyword(Keyword::Run), false), term(Class::Tag(TokenTag::PipeGt), false)], vec![term(Class::Keyword(Keyword::Run), false), term(Class::Tag(TokenTag::Plus), false)], vec![term(Class::Keyword(Keyword::Run), false), term(Class::Tag(TokenTag::Star), false)], vec![term(Class::Keyword(Keyword::Run), false), term(Class::Tag(TokenTag::Percent), false)], vec![term(Class::Keyword(Keyword::Run), false), term(Class::Tag(TokenTag::Lt), false)], vec![term(Class::Keyword(Keyword::Run), false), term(Class::Tag(TokenTag::Gt), false)], vec![term(Class::Keyword(Keyword::Run), false), term(Class::Tag(TokenTag::Le), false)], vec![term(Class::Keyword(Keyword::Run), false), term(Class::Tag(TokenTag::Ge), false)], vec![term(Class::Keyword(Keyword::Run), false), term(Class::Keyword(Keyword::And), false)], vec![term(Class::Keyword(Keyword::Run), false), term(Class::Keyword(Keyword::Or), false)], vec![term(Class::Keyword(Keyword::Run), false), term(Class::Tag(TokenTag::Dot), true)], vec![term(Class::Keyword(Keyword::Stream), false), term(Class::Tag(TokenTag::RParen), false)], vec![term(Class::Keyword(Keyword::Stream), false), term(Class::Tag(TokenTag::RBracket), false)], vec![term(Class::Keyword(Keyword::Stream), false), term(Class::Tag(TokenTag::RBrace), false)], vec![term(Class::Keyword(Keyword::Stream), false), term(Class::Tag(TokenTag::Comma), false)], vec![term(Class::Keyword(Keyword::Stream), false), term(Class::Tag(TokenTag::Semicolon), false)], vec![term(Class::Keyword(Keyword::Stream), false), term(Class::Tag(TokenTag::Newline), false)], vec![term(Class::Keyword(Keyword::Stream), false), term(Class::Tag(TokenTag::EqEq), false)], vec![term(Class::Keyword(Keyword::Stream), false), term(Class::Tag(TokenTag::BangEq), false)], vec![term(Class::Keyword(Keyword::Stream), false), term(Class::Tag(TokenTag::QuestionQuestion), false)], vec![term(Class::Keyword(Keyword::Stream), false), term(Class::Tag(TokenTag::Question), false)], vec![term(Class::Keyword(Keyword::Stream), false), term(Class::Tag(TokenTag::PipeGt), false)], vec![term(Class::Keyword(Keyword::Stream), false), term(Class::Tag(TokenTag::Plus), false)], vec![term(Class::Keyword(Keyword::Stream), false), term(Class::Tag(TokenTag::Star), false)], vec![term(Class::Keyword(Keyword::Stream), false), term(Class::Tag(TokenTag::Percent), false)], vec![term(Class::Keyword(Keyword::Stream), false), term(Class::Tag(TokenTag::Lt), false)], vec![term(Class::Keyword(Keyword::Stream), false), term(Class::Tag(TokenTag::Gt), false)], vec![term(Class::Keyword(Keyword::Stream), false), term(Class::Tag(TokenTag::Le), false)], vec![term(Class::Keyword(Keyword::Stream), false), term(Class::Tag(TokenTag::Ge), false)], vec![term(Class::Keyword(Keyword::Stream), false), term(Class::Keyword(Keyword::And), false)], vec![term(Class::Keyword(Keyword::Stream), false), term(Class::Keyword(Keyword::Or), false)], vec![term(Class::Keyword(Keyword::Stream), false), term(Class::Tag(TokenTag::Dot), true)], vec![term(Class::Keyword(Keyword::Stream), false), term(Class::Tag(TokenTag::LBracket), true)], vec![term(Class::Keyword(Keyword::Type), false), term(Class::Tag(TokenTag::RParen), false)], vec![term(Class::Keyword(Keyword::Type), false), term(Class::Tag(TokenTag::RBracket), false)], vec![term(Class::Keyword(Keyword::Type), false), term(Class::Tag(TokenTag::RBrace), false)], vec![term(Class::Keyword(Keyword::Type), false), term(Class::Tag(TokenTag::Comma), false)], vec![term(Class::Keyword(Keyword::Type), false), term(Class::Tag(TokenTag::Semicolon), false)], vec![term(Class::Keyword(Keyword::Type), false), term(Class::Tag(TokenTag::Newline), false)], vec![term(Class::Keyword(Keyword::Type), false), term(Class::Tag(TokenTag::EqEq), false)], vec![term(Class::Keyword(Keyword::Type), false), term(Class::Tag(TokenTag::BangEq), false)], vec![term(Class::Keyword(Keyword::Type), false), term(Class::Tag(TokenTag::QuestionQuestion), false)], vec![term(Class::Keyword(Keyword::Type), false), term(Class::Tag(TokenTag::Question), false)], vec![term(Class::Keyword(Keyword::Type), false), term(Class::Tag(TokenTag::PipeGt), false)], vec![term(Class::Keyword(Keyword::Type), false), term(Class::Tag(TokenTag::Plus), false)], vec![term(Class::Keyword(Keyword::Type), false), term(Class::Tag(TokenTag::Star), false)], vec![term(Class::Keyword(Keyword::Type), false), term(Class::Tag(TokenTag::Percent), false)], vec![term(Class::Keyword(Keyword::Type), false), term(Class::Tag(TokenTag::Lt), false)], vec![term(Class::Keyword(Keyword::Type), false), term(Class::Tag(TokenTag::Gt), false)], vec![term(Class::Keyword(Keyword::Type), false), term(Class::Tag(TokenTag::Le), false)], vec![term(Class::Keyword(Keyword::Type), false), term(Class::Tag(TokenTag::Ge), false)], vec![term(Class::Keyword(Keyword::Type), false), term(Class::Keyword(Keyword::And), false)], vec![term(Class::Keyword(Keyword::Type), false), term(Class::Keyword(Keyword::Or), false)], vec![term(Class::Keyword(Keyword::Type), false), term(Class::Tag(TokenTag::Dot), true)], vec![term(Class::Keyword(Keyword::Type), false), term(Class::Tag(TokenTag::LBracket), true)], vec![term(Class::Keyword(Keyword::Match), false), term(Class::Tag(TokenTag::RParen), false)], vec![term(Class::Keyword(Keyword::Match), false), term(Class::Tag(TokenTag::RBracket), false)], vec![term(Class::Keyword(Keyword::Match), false), term(Class::Tag(TokenTag::RBrace), false)], vec![term(Class::Keyword(Keyword::Match), false), term(Class::Tag(TokenTag::Comma), false)], vec![term(Class::Keyword(Keyword::Match), false), term(Class::Tag(TokenTag::Semicolon), false)], vec![term(Class::Keyword(Keyword::Match), false), term(Class::Tag(TokenTag::Newline), false)], vec![term(Class::Keyword(Keyword::Match), false), term(Class::Tag(TokenTag::EqEq), false)], vec![term(Class::Keyword(Keyword::Match), false), term(Class::Tag(TokenTag::BangEq), false)], vec![term(Class::Keyword(Keyword::Match), false), term(Class::Tag(TokenTag::QuestionQuestion), false)], vec![term(Class::Keyword(Keyword::Match), false), term(Class::Tag(TokenTag::Question), false)], vec![term(Class::Keyword(Keyword::Match), false), term(Class::Tag(TokenTag::PipeGt), false)], vec![term(Class::Keyword(Keyword::Match), false), term(Class::Tag(TokenTag::Plus), false)], vec![term(Class::Keyword(Keyword::Match), false), term(Class::Tag(TokenTag::Star), false)], vec![term(Class::Keyword(Keyword::Match), false), term(Class::Tag(TokenTag::Percent), false)], vec![term(Class::Keyword(Keyword::Match), false), term(Class::Tag(TokenTag::Lt), false)], vec![term(Class::Keyword(Keyword::Match), false), term(Class::Tag(TokenTag::Gt), false)], vec![term(Class::Keyword(Keyword::Match), false), term(Class::Tag(TokenTag::Le), false)], vec![term(Class::Keyword(Keyword::Match), false), term(Class::Tag(TokenTag::Ge), false)], vec![term(Class::Keyword(Keyword::Match), false), term(Class::Keyword(Keyword::And), false)], vec![term(Class::Keyword(Keyword::Match), false), term(Class::Keyword(Keyword::Or), false)], vec![term(Class::Keyword(Keyword::Match), false), term(Class::Tag(TokenTag::Dot), true)], vec![term(Class::Keyword(Keyword::Match), false), term(Class::Tag(TokenTag::LBracket), true)], vec![term(Class::Keyword(Keyword::Retry), false), term(Class::Tag(TokenTag::RParen), false)], vec![term(Class::Keyword(Keyword::Retry), false), term(Class::Tag(TokenTag::RBracket), false)], vec![term(Class::Keyword(Keyword::Retry), false), term(Class::Tag(TokenTag::RBrace), false)], vec![term(Class::Keyword(Keyword::Retry), false), term(Class::Tag(TokenTag::Comma), false)], vec![term(Class::Keyword(Keyword::Retry), false), term(Class::Tag(TokenTag::Semicolon), false)], vec![term(Class::Keyword(Keyword::Retry), false), term(Class::Tag(TokenTag::Newline), false)], vec![term(Class::Keyword(Keyword::Retry), false), term(Class::Tag(TokenTag::EqEq), false)], vec![term(Class::Keyword(Keyword::Retry), false), term(Class::Tag(TokenTag::BangEq), false)], vec![term(Class::Keyword(Keyword::Retry), false), term(Class::Tag(TokenTag::QuestionQuestion), false)], vec![term(Class::Keyword(Keyword::Retry), false), term(Class::Tag(TokenTag::Question), false)], vec![term(Class::Keyword(Keyword::Retry), false), term(Class::Tag(TokenTag::PipeGt), false)], vec![term(Class::Keyword(Keyword::Retry), false), term(Class::Tag(TokenTag::Plus), false)], vec![term(Class::Keyword(Keyword::Retry), false), term(Class::Tag(TokenTag::Star), false)], vec![term(Class::Keyword(Keyword::Retry), false), term(Class::Tag(TokenTag::Percent), false)], vec![term(Class::Keyword(Keyword::Retry), false), term(Class::Tag(TokenTag::Lt), false)], vec![term(Class::Keyword(Keyword::Retry), false), term(Class::Tag(TokenTag::Gt), false)], vec![term(Class::Keyword(Keyword::Retry), false), term(Class::Tag(TokenTag::Le), false)], vec![term(Class::Keyword(Keyword::Retry), false), term(Class::Tag(TokenTag::Ge), false)], vec![term(Class::Keyword(Keyword::Retry), false), term(Class::Keyword(Keyword::And), false)], vec![term(Class::Keyword(Keyword::Retry), false), term(Class::Keyword(Keyword::Or), false)], vec![term(Class::Keyword(Keyword::Retry), false), term(Class::Tag(TokenTag::Dot), true)], vec![term(Class::Keyword(Keyword::Loop), false), term(Class::Tag(TokenTag::RParen), false)], vec![term(Class::Keyword(Keyword::Loop), false), term(Class::Tag(TokenTag::RBracket), false)], vec![term(Class::Keyword(Keyword::Loop), false), term(Class::Tag(TokenTag::RBrace), false)], vec![term(Class::Keyword(Keyword::Loop), false), term(Class::Tag(TokenTag::Comma), false)], vec![term(Class::Keyword(Keyword::Loop), false), term(Class::Tag(TokenTag::Semicolon), false)], vec![term(Class::Keyword(Keyword::Loop), false), term(Class::Tag(TokenTag::Newline), false)], vec![term(Class::Keyword(Keyword::Loop), false), term(Class::Tag(TokenTag::EqEq), false)], vec![term(Class::Keyword(Keyword::Loop), false), term(Class::Tag(TokenTag::BangEq), false)], vec![term(Class::Keyword(Keyword::Loop), false), term(Class::Tag(TokenTag::QuestionQuestion), false)], vec![term(Class::Keyword(Keyword::Loop), false), term(Class::Tag(TokenTag::Question), false)], vec![term(Class::Keyword(Keyword::Loop), false), term(Class::Tag(TokenTag::PipeGt), false)], vec![term(Class::Keyword(Keyword::Loop), false), term(Class::Tag(TokenTag::Plus), false)], vec![term(Class::Keyword(Keyword::Loop), false), term(Class::Tag(TokenTag::Star), false)], vec![term(Class::Keyword(Keyword::Loop), false), term(Class::Tag(TokenTag::Percent), false)], vec![term(Class::Keyword(Keyword::Loop), false), term(Class::Tag(TokenTag::Lt), false)], vec![term(Class::Keyword(Keyword::Loop), false), term(Class::Tag(TokenTag::Gt), false)], vec![term(Class::Keyword(Keyword::Loop), false), term(Class::Tag(TokenTag::Le), false)], vec![term(Class::Keyword(Keyword::Loop), false), term(Class::Tag(TokenTag::Ge), false)], vec![term(Class::Keyword(Keyword::Loop), false), term(Class::Keyword(Keyword::And), false)], vec![term(Class::Keyword(Keyword::Loop), false), term(Class::Keyword(Keyword::Or), false)], vec![term(Class::Keyword(Keyword::Loop), false), term(Class::Tag(TokenTag::Dot), true)], vec![term(Class::Keyword(Keyword::Loop), false), term(Class::Tag(TokenTag::LBracket), true)], vec![term(Class::Keyword(Keyword::Spawn), false), term(Class::Tag(TokenTag::RParen), false)], vec![term(Class::Keyword(Keyword::Spawn), false), term(Class::Tag(TokenTag::RBracket), false)], vec![term(Class::Keyword(Keyword::Spawn), false), term(Class::Tag(TokenTag::RBrace), false)], vec![term(Class::Keyword(Keyword::Spawn), false), term(Class::Tag(TokenTag::Comma), false)], vec![term(Class::Keyword(Keyword::Spawn), false), term(Class::Tag(TokenTag::Semicolon), false)], vec![term(Class::Keyword(Keyword::Spawn), false), term(Class::Tag(TokenTag::Newline), false)], vec![term(Class::Keyword(Keyword::Spawn), false), term(Class::Tag(TokenTag::EqEq), false)], vec![term(Class::Keyword(Keyword::Spawn), false), term(Class::Tag(TokenTag::BangEq), false)], vec![term(Class::Keyword(Keyword::Spawn), false), term(Class::Tag(TokenTag::QuestionQuestion), false)], vec![term(Class::Keyword(Keyword::Spawn), false), term(Class::Tag(TokenTag::Question), false)], vec![term(Class::Keyword(Keyword::Spawn), false), term(Class::Tag(TokenTag::PipeGt), false)], vec![term(Class::Keyword(Keyword::Spawn), false), term(Class::Tag(TokenTag::Plus), false)], vec![term(Class::Keyword(Keyword::Spawn), false), term(Class::Tag(TokenTag::Star), false)], vec![term(Class::Keyword(Keyword::Spawn), false), term(Class::Tag(TokenTag::Percent), false)], vec![term(Class::Keyword(Keyword::Spawn), false), term(Class::Tag(TokenTag::Lt), false)], vec![term(Class::Keyword(Keyword::Spawn), false), term(Class::Tag(TokenTag::Gt), false)], vec![term(Class::Keyword(Keyword::Spawn), false), term(Class::Tag(TokenTag::Le), false)], vec![term(Class::Keyword(Keyword::Spawn), false), term(Class::Tag(TokenTag::Ge), false)], vec![term(Class::Keyword(Keyword::Spawn), false), term(Class::Keyword(Keyword::And), false)], vec![term(Class::Keyword(Keyword::Spawn), false), term(Class::Keyword(Keyword::Or), false)], vec![term(Class::Keyword(Keyword::Spawn), false), term(Class::Tag(TokenTag::Dot), true)], vec![term(Class::Keyword(Keyword::Spawn), false), term(Class::Tag(TokenTag::LBracket), true)]]),
            ]),
            Item::Not(vec![vec![term(Class::Keyword(Keyword::Let), false)], vec![term(Class::Keyword(Keyword::Const), false)], vec![term(Class::Keyword(Keyword::Var), false)], vec![term(Class::Keyword(Keyword::Assert), false)], vec![term(Class::Keyword(Keyword::If), false)], vec![term(Class::Keyword(Keyword::While), false)], vec![term(Class::Keyword(Keyword::For), false)], vec![term(Class::Keyword(Keyword::Loop), false)], vec![term(Class::Keyword(Keyword::Return), false)], vec![term(Class::Keyword(Keyword::Yield), false)], vec![term(Class::Keyword(Keyword::Defer), false)], vec![term(Class::Keyword(Keyword::Errdefer), false)], vec![term(Class::Keyword(Keyword::Break), false)], vec![term(Class::Keyword(Keyword::Continue), false)], vec![term(Class::Keyword(Keyword::Match), false)], vec![term(Class::Keyword(Keyword::Proc), false)], vec![term(Class::Keyword(Keyword::Pure), false)], vec![term(Class::Keyword(Keyword::Stream), false)], vec![term(Class::Keyword(Keyword::Use), false)], vec![term(Class::Keyword(Keyword::Guard), false)], vec![term(Class::Keyword(Keyword::With), false)], vec![term(Class::Keyword(Keyword::Enum), false)], vec![term(Class::Keyword(Keyword::Type), false)], vec![term(Class::Keyword(Keyword::Export), false)], vec![term(Class::Keyword(Keyword::Run), false)], vec![term(Class::Word("test"), false), term(Class::Name, false)], vec![term(Class::Word("on"), false), term(Class::Name, false)], vec![term(Class::Word("on"), false), term(Class::Tag(TokenTag::Int), false)], vec![term(Class::Word("cli"), false), term(Class::Tag(TokenTag::Ident), false), term(Class::Tag(TokenTag::LParen), false)], vec![term(Class::Word("error"), false), term(Class::Name, false), term(Class::Tag(TokenTag::Equals), false)], vec![term(Class::Word("nominal"), false), term(Class::Keyword(Keyword::Type), false)], vec![term(Class::Word("exit"), false), term(Class::Tag(TokenTag::Question), false)], vec![term(Class::Word("fail"), false), term(Class::Tag(TokenTag::Question), false)], vec![term(Class::Name, false), term(Class::Keyword(Keyword::When), false)], vec![term(Class::Name, false), term(Class::Keyword(Keyword::Unless), false)], vec![term(Class::Keyword(Keyword::Within), false)], vec![term(Class::Word("tempdir"), false), term(Class::Tag(TokenTag::Ident), false), term(Class::Tag(TokenTag::LBrace), false)]]),
        ]),
        Item::NameStatement(NameStatementForm::Expression),
        Item::Rule("expression"),
        Item::Rule("postfix_guard"),
    ])
}

fn r52_if_statement() -> Item {
    Item::Seq(vec![
        Item::Term(term(Class::Keyword(Keyword::If), false)),
        Item::Rule("condition"),
        Item::Rule("block"),
        Item::Star(Box::new(Item::Seq(vec![
            Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
            Item::Term(term(Class::Keyword(Keyword::Else), false)),
            Item::Term(term(Class::Keyword(Keyword::If), false)),
            Item::Rule("condition"),
            Item::Rule("block"),
        ]))),
        Item::Opt(Box::new(Item::Seq(vec![
            Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
            Item::Term(term(Class::Keyword(Keyword::Else), false)),
            Item::Rule("block"),
        ]))),
    ])
}

fn r53_condition() -> Item {
    Item::Seq(vec![
        Item::Not(vec![vec![term(Class::Tag(TokenTag::LBracket), false), term(Class::Tag(TokenTag::DollarIdent), false)], vec![term(Class::Tag(TokenTag::LBracket), false), term(Class::Tag(TokenTag::DollarLBrace), false)], vec![term(Class::Tag(TokenTag::LBracket), false), term(Class::Tag(TokenTag::Minus), false), term(Class::Tag(TokenTag::Ident), true)], vec![term(Class::Tag(TokenTag::LBracket), false), term(Class::Tag(TokenTag::LBracket), false), term(Class::Tag(TokenTag::DollarIdent), false)], vec![term(Class::Tag(TokenTag::LBracket), false), term(Class::Tag(TokenTag::LBracket), false), term(Class::Tag(TokenTag::DollarLBrace), false)], vec![term(Class::Tag(TokenTag::LBracket), false), term(Class::Tag(TokenTag::LBracket), false), term(Class::Tag(TokenTag::Minus), false), term(Class::Tag(TokenTag::Ident), true)]]),
        Item::Alt(vec![
            Item::Seq(vec![
                Item::Term(term(Class::Keyword(Keyword::Let), false)),
                Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
                Item::Rule("pattern"),
                Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
                Item::Term(term(Class::Tag(TokenTag::Equals), false)),
                Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
                Item::Rule("condition_expression"),
            ]),
            Item::Rule("condition_expression"),
        ]),
    ])
}

fn r54_while_statement() -> Item {
    Item::Seq(vec![
        Item::Term(term(Class::Keyword(Keyword::While), false)),
        Item::Rule("condition"),
        Item::Rule("block"),
    ])
}

fn r55_for_statement() -> Item {
    Item::Seq(vec![
        Item::Term(term(Class::Keyword(Keyword::For), false)),
        Item::Opt(Box::new(Item::Seq(vec![
            Item::Term(term(Class::Tag(TokenTag::Ident), false)),
            Item::Term(term(Class::Tag(TokenTag::Comma), false)),
        ]))),
        Item::Rule("loop_target"),
        Item::Term(term(Class::Keyword(Keyword::In), false)),
        Item::Rule("condition_expression"),
        Item::Rule("block"),
    ])
}

fn r56_loop_target() -> Item {
    Item::Alt(vec![
        Item::Rule("binding_target"),
        Item::Seq(vec![
            Item::Term(term(Class::Tag(TokenTag::LParen), false)),
            Item::Term(term(Class::Tag(TokenTag::Ident), false)),
            Item::Term(term(Class::Tag(TokenTag::Comma), false)),
            Item::Term(term(Class::Tag(TokenTag::Ident), false)),
            Item::Term(term(Class::Tag(TokenTag::RParen), false)),
        ]),
    ])
}

fn r57_loop_statement() -> Item {
    Item::Seq(vec![
        Item::Term(term(Class::Keyword(Keyword::Loop), false)),
        Item::Rule("block"),
    ])
}

fn r58_without_statement() -> Item {
    Item::Seq(vec![
        Item::Term(term(Class::Word("without"), false)),
        Item::Line(Box::new(Item::Seq(vec![
            Item::Alt(vec![
                Item::Term(term(Class::Word("fs"), false)),
                Item::Term(term(Class::Word("net"), false)),
                Item::Term(term(Class::Word("process"), false)),
                Item::Term(term(Class::Word("env"), false)),
                Item::Term(term(Class::Word("time"), false)),
                Item::Term(term(Class::Word("error"), false)),
                Item::Term(term(Class::Word("io"), false)),
            ]),
            Item::Star(Box::new(Item::Seq(vec![
                Item::Term(term(Class::Tag(TokenTag::Comma), false)),
                Item::Alt(vec![
                    Item::Term(term(Class::Word("fs"), false)),
                    Item::Term(term(Class::Word("net"), false)),
                    Item::Term(term(Class::Word("process"), false)),
                    Item::Term(term(Class::Word("env"), false)),
                    Item::Term(term(Class::Word("time"), false)),
                    Item::Term(term(Class::Word("error"), false)),
                    Item::Term(term(Class::Word("io"), false)),
                ]),
            ]))),
        ]))),
        Item::Rule("block"),
    ])
}

fn r59_atomically_statement() -> Item {
    Item::Seq(vec![
        Item::Term(term(Class::Keyword(Keyword::Atomically), false)),
        Item::Term(term(Class::Word("replace"), false)),
        Item::Rule("condition_expression"),
        Item::Term(term(Class::Word("as"), false)),
        Item::Term(term(Class::Tag(TokenTag::Ident), false)),
        Item::Rule("block"),
    ])
}

fn r60_match_statement() -> Item {
    Item::Seq(vec![
        Item::Term(term(Class::Keyword(Keyword::Match), false)),
        Item::Rule("condition_expression"),
        Item::Term(term(Class::Tag(TokenTag::LBrace), false)),
        Item::Star(Box::new(Item::Alt(vec![
            Item::Rule("separator"),
            Item::Seq(vec![
                Item::Rule("arm_head"),
                Item::Rule("arm_body"),
            ]),
        ]))),
        Item::Opt(Box::new(Item::Alt(vec![
            Item::Seq(vec![
                Item::Rule("arm_head"),
                Item::Rule("arm_statement"),
            ]),
            Item::Seq(vec![
                Item::Rule("else_arm_head"),
                Item::Alt(vec![
                    Item::Rule("arm_body"),
                    Item::Rule("arm_statement"),
                ]),
                Item::Star(Box::new(Item::Rule("separator"))),
            ]),
        ]))),
        Item::Term(term(Class::Tag(TokenTag::RBrace), false)),
    ])
}

fn r61_arm_head() -> Item {
    Item::Seq(vec![
        Item::Not(vec![vec![term(Class::Tag(TokenTag::Dot), false), term(Class::Tag(TokenTag::Ident), false)]]),
        Item::Rule("pattern"),
        Item::Opt(Box::new(Item::Seq(vec![
            Item::Term(term(Class::Keyword(Keyword::If), false)),
            Item::Rule("expression"),
        ]))),
        Item::Term(term(Class::Tag(TokenTag::FatArrow), false)),
    ])
}

fn r62_else_arm_head() -> Item {
    Item::Seq(vec![
        Item::Term(term(Class::Keyword(Keyword::Else), false)),
        Item::Term(term(Class::Tag(TokenTag::FatArrow), false)),
    ])
}

fn r63_arm_body() -> Item {
    Item::Alt(vec![
        Item::Seq(vec![
            Item::Alt(vec![
                Item::Rule("block"),
                Item::Rule("compound_statement"),
            ]),
            Item::Opt(Box::new(Item::Term(term(Class::Tag(TokenTag::Comma), false)))),
        ]),
        Item::Seq(vec![
            Item::Rule("arm_statement"),
            Item::Rule("separator"),
        ]),
        Item::Seq(vec![
            Item::Not(vec![vec![term(Class::Keyword(Keyword::Assert), false)], vec![term(Class::Word("error"), false), term(Class::Tag(TokenTag::Ident), false), term(Class::Tag(TokenTag::Equals), false)], vec![term(Class::Keyword(Keyword::Export), false), term(Class::Word("error"), false)]]),
            Item::Rule("arm_statement"),
            Item::Term(term(Class::Tag(TokenTag::Comma), false)),
        ]),
    ])
}

fn r64_arm_statement() -> Item {
    Item::Alt(vec![
        Item::Seq(vec![
            Item::Not(vec![vec![term(Class::Tag(TokenTag::LBrace), false)]]),
            Item::Rule("simple_statement"),
        ]),
        Item::Seq(vec![
            Item::Peek(vec![vec![term(Class::Tag(TokenTag::LBrace), false), term(Class::Tag(TokenTag::Dot), false), term(Class::Tag(TokenTag::Dot), false)], vec![term(Class::Tag(TokenTag::LBrace), false), term(Class::Tag(TokenTag::LBracket), false)], vec![term(Class::Tag(TokenTag::LBrace), false), term(Class::Label, false), term(Class::Tag(TokenTag::Colon), false)], vec![term(Class::Tag(TokenTag::LBrace), false), term(Class::Label, false), term(Class::Tag(TokenTag::Dot), false)], vec![term(Class::Tag(TokenTag::LBrace), false), term(Class::Tag(TokenTag::String), false), term(Class::Tag(TokenTag::Colon), false)], vec![term(Class::Tag(TokenTag::LBrace), false), term(Class::Tag(TokenTag::Newline), false), term(Class::Tag(TokenTag::Dot), false), term(Class::Tag(TokenTag::Dot), false)], vec![term(Class::Tag(TokenTag::LBrace), false), term(Class::Tag(TokenTag::Newline), false), term(Class::Tag(TokenTag::LBracket), false)], vec![term(Class::Tag(TokenTag::LBrace), false), term(Class::Tag(TokenTag::Newline), false), term(Class::Label, false), term(Class::Tag(TokenTag::Colon), false)], vec![term(Class::Tag(TokenTag::LBrace), false), term(Class::Tag(TokenTag::Newline), false), term(Class::Label, false), term(Class::Tag(TokenTag::Dot), false)], vec![term(Class::Tag(TokenTag::LBrace), false), term(Class::Tag(TokenTag::Newline), false), term(Class::Tag(TokenTag::String), false), term(Class::Tag(TokenTag::Colon), false)]]),
            Item::Rule("record_expression"),
            Item::Opt(Box::new(Item::Term(term(Class::Tag(TokenTag::Question), false)))),
        ]),
    ])
}

fn r65_guard_statement() -> Item {
    Item::Seq(vec![
        Item::Term(term(Class::Keyword(Keyword::Guard), false)),
        Item::Alt(vec![
            Item::Seq(vec![
                Item::Not(vec![vec![term(Class::Keyword(Keyword::Let), false)]]),
                Item::Rule("guard_condition"),
                Item::Term(term(Class::Keyword(Keyword::Else), false)),
                Item::Rule("block"),
            ]),
            Item::Seq(vec![
                Item::Term(term(Class::Keyword(Keyword::Let), false)),
                Item::Rule("binding_target"),
                Item::Opt(Box::new(Item::Seq(vec![
                    Item::Term(term(Class::Tag(TokenTag::Colon), false)),
                    Item::Rule("type_expr"),
                ]))),
                Item::Term(term(Class::Tag(TokenTag::Equals), false)),
                Item::Alt(vec![
                    Item::Rule("expression_item"),
                    Item::Seq(vec![
                        Item::Rule("run_form"),
                        Item::Term(term(Class::Tag(TokenTag::Question), false)),
                    ]),
                ]),
                Item::Term(term(Class::Keyword(Keyword::Else), false)),
                Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
                Item::Rule("block"),
            ]),
        ]),
    ])
}

fn r66_guard_condition() -> Item {
    Item::Seq(vec![
        Item::Not(vec![vec![term(Class::Tag(TokenTag::LBracket), false), term(Class::Tag(TokenTag::DollarIdent), false)], vec![term(Class::Tag(TokenTag::LBracket), false), term(Class::Tag(TokenTag::DollarLBrace), false)], vec![term(Class::Tag(TokenTag::LBracket), false), term(Class::Tag(TokenTag::Minus), false), term(Class::Tag(TokenTag::Ident), true)], vec![term(Class::Tag(TokenTag::LBracket), false), term(Class::Tag(TokenTag::LBracket), false), term(Class::Tag(TokenTag::DollarIdent), false)], vec![term(Class::Tag(TokenTag::LBracket), false), term(Class::Tag(TokenTag::LBracket), false), term(Class::Tag(TokenTag::DollarLBrace), false)], vec![term(Class::Tag(TokenTag::LBracket), false), term(Class::Tag(TokenTag::LBracket), false), term(Class::Tag(TokenTag::Minus), false), term(Class::Tag(TokenTag::Ident), true)]]),
        Item::Rule("expression"),
    ])
}

fn r67_expression_value() -> Item {
    Item::Seq(vec![
        Item::Alt(vec![
            Item::Seq(vec![
                Item::Not(vec![vec![term(Class::Keyword(Keyword::Run), false), term(Class::Tag(TokenTag::Dot), true), term(Class::Word("status"), true)], vec![term(Class::Keyword(Keyword::Run), false), term(Class::Tag(TokenTag::Dot), true), term(Class::Word("text"), true)], vec![term(Class::Keyword(Keyword::Run), false), term(Class::Tag(TokenTag::Dot), true), term(Class::Word("bytes"), true)], vec![term(Class::Keyword(Keyword::Run), false), term(Class::Tag(TokenTag::Dot), true), term(Class::Word("capture"), true)], vec![term(Class::Keyword(Keyword::Run), false), term(Class::Tag(TokenTag::Dot), true), term(Class::Keyword(Keyword::Stream), true)], vec![term(Class::Keyword(Keyword::Run), false), term(Class::Tag(TokenTag::Dot), true), term(Class::Word("builtin"), true)]]),
                Item::Peek(vec![vec![term(Class::Keyword(Keyword::Run), false), term(Class::Tag(TokenTag::RParen), false)], vec![term(Class::Keyword(Keyword::Run), false), term(Class::Tag(TokenTag::RBracket), false)], vec![term(Class::Keyword(Keyword::Run), false), term(Class::Tag(TokenTag::RBrace), false)], vec![term(Class::Keyword(Keyword::Run), false), term(Class::Tag(TokenTag::Comma), false)], vec![term(Class::Keyword(Keyword::Run), false), term(Class::Tag(TokenTag::Semicolon), false)], vec![term(Class::Keyword(Keyword::Run), false), term(Class::Tag(TokenTag::Newline), false)], vec![term(Class::Keyword(Keyword::Run), false), term(Class::Tag(TokenTag::EqEq), false)], vec![term(Class::Keyword(Keyword::Run), false), term(Class::Tag(TokenTag::BangEq), false)], vec![term(Class::Keyword(Keyword::Run), false), term(Class::Tag(TokenTag::QuestionQuestion), false)], vec![term(Class::Keyword(Keyword::Run), false), term(Class::Tag(TokenTag::Question), false)], vec![term(Class::Keyword(Keyword::Run), false), term(Class::Tag(TokenTag::PipeGt), false)], vec![term(Class::Keyword(Keyword::Run), false), term(Class::Tag(TokenTag::Plus), false)], vec![term(Class::Keyword(Keyword::Run), false), term(Class::Tag(TokenTag::Star), false)], vec![term(Class::Keyword(Keyword::Run), false), term(Class::Tag(TokenTag::Percent), false)], vec![term(Class::Keyword(Keyword::Run), false), term(Class::Tag(TokenTag::Lt), false)], vec![term(Class::Keyword(Keyword::Run), false), term(Class::Tag(TokenTag::Gt), false)], vec![term(Class::Keyword(Keyword::Run), false), term(Class::Tag(TokenTag::Le), false)], vec![term(Class::Keyword(Keyword::Run), false), term(Class::Tag(TokenTag::Ge), false)], vec![term(Class::Keyword(Keyword::Run), false), term(Class::Keyword(Keyword::And), false)], vec![term(Class::Keyword(Keyword::Run), false), term(Class::Keyword(Keyword::Or), false)], vec![term(Class::Keyword(Keyword::Run), false), term(Class::Tag(TokenTag::Dot), true)], vec![term(Class::Keyword(Keyword::Stream), false), term(Class::Tag(TokenTag::RParen), false)], vec![term(Class::Keyword(Keyword::Stream), false), term(Class::Tag(TokenTag::RBracket), false)], vec![term(Class::Keyword(Keyword::Stream), false), term(Class::Tag(TokenTag::RBrace), false)], vec![term(Class::Keyword(Keyword::Stream), false), term(Class::Tag(TokenTag::Comma), false)], vec![term(Class::Keyword(Keyword::Stream), false), term(Class::Tag(TokenTag::Semicolon), false)], vec![term(Class::Keyword(Keyword::Stream), false), term(Class::Tag(TokenTag::Newline), false)], vec![term(Class::Keyword(Keyword::Stream), false), term(Class::Tag(TokenTag::EqEq), false)], vec![term(Class::Keyword(Keyword::Stream), false), term(Class::Tag(TokenTag::BangEq), false)], vec![term(Class::Keyword(Keyword::Stream), false), term(Class::Tag(TokenTag::QuestionQuestion), false)], vec![term(Class::Keyword(Keyword::Stream), false), term(Class::Tag(TokenTag::Question), false)], vec![term(Class::Keyword(Keyword::Stream), false), term(Class::Tag(TokenTag::PipeGt), false)], vec![term(Class::Keyword(Keyword::Stream), false), term(Class::Tag(TokenTag::Plus), false)], vec![term(Class::Keyword(Keyword::Stream), false), term(Class::Tag(TokenTag::Star), false)], vec![term(Class::Keyword(Keyword::Stream), false), term(Class::Tag(TokenTag::Percent), false)], vec![term(Class::Keyword(Keyword::Stream), false), term(Class::Tag(TokenTag::Lt), false)], vec![term(Class::Keyword(Keyword::Stream), false), term(Class::Tag(TokenTag::Gt), false)], vec![term(Class::Keyword(Keyword::Stream), false), term(Class::Tag(TokenTag::Le), false)], vec![term(Class::Keyword(Keyword::Stream), false), term(Class::Tag(TokenTag::Ge), false)], vec![term(Class::Keyword(Keyword::Stream), false), term(Class::Keyword(Keyword::And), false)], vec![term(Class::Keyword(Keyword::Stream), false), term(Class::Keyword(Keyword::Or), false)], vec![term(Class::Keyword(Keyword::Stream), false), term(Class::Tag(TokenTag::Dot), true)], vec![term(Class::Keyword(Keyword::Stream), false), term(Class::Tag(TokenTag::LBracket), true)], vec![term(Class::Keyword(Keyword::Type), false), term(Class::Tag(TokenTag::RParen), false)], vec![term(Class::Keyword(Keyword::Type), false), term(Class::Tag(TokenTag::RBracket), false)], vec![term(Class::Keyword(Keyword::Type), false), term(Class::Tag(TokenTag::RBrace), false)], vec![term(Class::Keyword(Keyword::Type), false), term(Class::Tag(TokenTag::Comma), false)], vec![term(Class::Keyword(Keyword::Type), false), term(Class::Tag(TokenTag::Semicolon), false)], vec![term(Class::Keyword(Keyword::Type), false), term(Class::Tag(TokenTag::Newline), false)], vec![term(Class::Keyword(Keyword::Type), false), term(Class::Tag(TokenTag::EqEq), false)], vec![term(Class::Keyword(Keyword::Type), false), term(Class::Tag(TokenTag::BangEq), false)], vec![term(Class::Keyword(Keyword::Type), false), term(Class::Tag(TokenTag::QuestionQuestion), false)], vec![term(Class::Keyword(Keyword::Type), false), term(Class::Tag(TokenTag::Question), false)], vec![term(Class::Keyword(Keyword::Type), false), term(Class::Tag(TokenTag::PipeGt), false)], vec![term(Class::Keyword(Keyword::Type), false), term(Class::Tag(TokenTag::Plus), false)], vec![term(Class::Keyword(Keyword::Type), false), term(Class::Tag(TokenTag::Star), false)], vec![term(Class::Keyword(Keyword::Type), false), term(Class::Tag(TokenTag::Percent), false)], vec![term(Class::Keyword(Keyword::Type), false), term(Class::Tag(TokenTag::Lt), false)], vec![term(Class::Keyword(Keyword::Type), false), term(Class::Tag(TokenTag::Gt), false)], vec![term(Class::Keyword(Keyword::Type), false), term(Class::Tag(TokenTag::Le), false)], vec![term(Class::Keyword(Keyword::Type), false), term(Class::Tag(TokenTag::Ge), false)], vec![term(Class::Keyword(Keyword::Type), false), term(Class::Keyword(Keyword::And), false)], vec![term(Class::Keyword(Keyword::Type), false), term(Class::Keyword(Keyword::Or), false)], vec![term(Class::Keyword(Keyword::Type), false), term(Class::Tag(TokenTag::Dot), true)], vec![term(Class::Keyword(Keyword::Type), false), term(Class::Tag(TokenTag::LBracket), true)], vec![term(Class::Keyword(Keyword::Match), false), term(Class::Tag(TokenTag::RParen), false)], vec![term(Class::Keyword(Keyword::Match), false), term(Class::Tag(TokenTag::RBracket), false)], vec![term(Class::Keyword(Keyword::Match), false), term(Class::Tag(TokenTag::RBrace), false)], vec![term(Class::Keyword(Keyword::Match), false), term(Class::Tag(TokenTag::Comma), false)], vec![term(Class::Keyword(Keyword::Match), false), term(Class::Tag(TokenTag::Semicolon), false)], vec![term(Class::Keyword(Keyword::Match), false), term(Class::Tag(TokenTag::Newline), false)], vec![term(Class::Keyword(Keyword::Match), false), term(Class::Tag(TokenTag::EqEq), false)], vec![term(Class::Keyword(Keyword::Match), false), term(Class::Tag(TokenTag::BangEq), false)], vec![term(Class::Keyword(Keyword::Match), false), term(Class::Tag(TokenTag::QuestionQuestion), false)], vec![term(Class::Keyword(Keyword::Match), false), term(Class::Tag(TokenTag::Question), false)], vec![term(Class::Keyword(Keyword::Match), false), term(Class::Tag(TokenTag::PipeGt), false)], vec![term(Class::Keyword(Keyword::Match), false), term(Class::Tag(TokenTag::Plus), false)], vec![term(Class::Keyword(Keyword::Match), false), term(Class::Tag(TokenTag::Star), false)], vec![term(Class::Keyword(Keyword::Match), false), term(Class::Tag(TokenTag::Percent), false)], vec![term(Class::Keyword(Keyword::Match), false), term(Class::Tag(TokenTag::Lt), false)], vec![term(Class::Keyword(Keyword::Match), false), term(Class::Tag(TokenTag::Gt), false)], vec![term(Class::Keyword(Keyword::Match), false), term(Class::Tag(TokenTag::Le), false)], vec![term(Class::Keyword(Keyword::Match), false), term(Class::Tag(TokenTag::Ge), false)], vec![term(Class::Keyword(Keyword::Match), false), term(Class::Keyword(Keyword::And), false)], vec![term(Class::Keyword(Keyword::Match), false), term(Class::Keyword(Keyword::Or), false)], vec![term(Class::Keyword(Keyword::Match), false), term(Class::Tag(TokenTag::Dot), true)], vec![term(Class::Keyword(Keyword::Match), false), term(Class::Tag(TokenTag::LBracket), true)], vec![term(Class::Keyword(Keyword::Retry), false), term(Class::Tag(TokenTag::RParen), false)], vec![term(Class::Keyword(Keyword::Retry), false), term(Class::Tag(TokenTag::RBracket), false)], vec![term(Class::Keyword(Keyword::Retry), false), term(Class::Tag(TokenTag::RBrace), false)], vec![term(Class::Keyword(Keyword::Retry), false), term(Class::Tag(TokenTag::Comma), false)], vec![term(Class::Keyword(Keyword::Retry), false), term(Class::Tag(TokenTag::Semicolon), false)], vec![term(Class::Keyword(Keyword::Retry), false), term(Class::Tag(TokenTag::Newline), false)], vec![term(Class::Keyword(Keyword::Retry), false), term(Class::Tag(TokenTag::EqEq), false)], vec![term(Class::Keyword(Keyword::Retry), false), term(Class::Tag(TokenTag::BangEq), false)], vec![term(Class::Keyword(Keyword::Retry), false), term(Class::Tag(TokenTag::QuestionQuestion), false)], vec![term(Class::Keyword(Keyword::Retry), false), term(Class::Tag(TokenTag::Question), false)], vec![term(Class::Keyword(Keyword::Retry), false), term(Class::Tag(TokenTag::PipeGt), false)], vec![term(Class::Keyword(Keyword::Retry), false), term(Class::Tag(TokenTag::Plus), false)], vec![term(Class::Keyword(Keyword::Retry), false), term(Class::Tag(TokenTag::Star), false)], vec![term(Class::Keyword(Keyword::Retry), false), term(Class::Tag(TokenTag::Percent), false)], vec![term(Class::Keyword(Keyword::Retry), false), term(Class::Tag(TokenTag::Lt), false)], vec![term(Class::Keyword(Keyword::Retry), false), term(Class::Tag(TokenTag::Gt), false)], vec![term(Class::Keyword(Keyword::Retry), false), term(Class::Tag(TokenTag::Le), false)], vec![term(Class::Keyword(Keyword::Retry), false), term(Class::Tag(TokenTag::Ge), false)], vec![term(Class::Keyword(Keyword::Retry), false), term(Class::Keyword(Keyword::And), false)], vec![term(Class::Keyword(Keyword::Retry), false), term(Class::Keyword(Keyword::Or), false)], vec![term(Class::Keyword(Keyword::Retry), false), term(Class::Tag(TokenTag::Dot), true)], vec![term(Class::Keyword(Keyword::Loop), false), term(Class::Tag(TokenTag::RParen), false)], vec![term(Class::Keyword(Keyword::Loop), false), term(Class::Tag(TokenTag::RBracket), false)], vec![term(Class::Keyword(Keyword::Loop), false), term(Class::Tag(TokenTag::RBrace), false)], vec![term(Class::Keyword(Keyword::Loop), false), term(Class::Tag(TokenTag::Comma), false)], vec![term(Class::Keyword(Keyword::Loop), false), term(Class::Tag(TokenTag::Semicolon), false)], vec![term(Class::Keyword(Keyword::Loop), false), term(Class::Tag(TokenTag::Newline), false)], vec![term(Class::Keyword(Keyword::Loop), false), term(Class::Tag(TokenTag::EqEq), false)], vec![term(Class::Keyword(Keyword::Loop), false), term(Class::Tag(TokenTag::BangEq), false)], vec![term(Class::Keyword(Keyword::Loop), false), term(Class::Tag(TokenTag::QuestionQuestion), false)], vec![term(Class::Keyword(Keyword::Loop), false), term(Class::Tag(TokenTag::Question), false)], vec![term(Class::Keyword(Keyword::Loop), false), term(Class::Tag(TokenTag::PipeGt), false)], vec![term(Class::Keyword(Keyword::Loop), false), term(Class::Tag(TokenTag::Plus), false)], vec![term(Class::Keyword(Keyword::Loop), false), term(Class::Tag(TokenTag::Star), false)], vec![term(Class::Keyword(Keyword::Loop), false), term(Class::Tag(TokenTag::Percent), false)], vec![term(Class::Keyword(Keyword::Loop), false), term(Class::Tag(TokenTag::Lt), false)], vec![term(Class::Keyword(Keyword::Loop), false), term(Class::Tag(TokenTag::Gt), false)], vec![term(Class::Keyword(Keyword::Loop), false), term(Class::Tag(TokenTag::Le), false)], vec![term(Class::Keyword(Keyword::Loop), false), term(Class::Tag(TokenTag::Ge), false)], vec![term(Class::Keyword(Keyword::Loop), false), term(Class::Keyword(Keyword::And), false)], vec![term(Class::Keyword(Keyword::Loop), false), term(Class::Keyword(Keyword::Or), false)], vec![term(Class::Keyword(Keyword::Loop), false), term(Class::Tag(TokenTag::Dot), true)], vec![term(Class::Keyword(Keyword::Loop), false), term(Class::Tag(TokenTag::LBracket), true)], vec![term(Class::Keyword(Keyword::Spawn), false), term(Class::Tag(TokenTag::RParen), false)], vec![term(Class::Keyword(Keyword::Spawn), false), term(Class::Tag(TokenTag::RBracket), false)], vec![term(Class::Keyword(Keyword::Spawn), false), term(Class::Tag(TokenTag::RBrace), false)], vec![term(Class::Keyword(Keyword::Spawn), false), term(Class::Tag(TokenTag::Comma), false)], vec![term(Class::Keyword(Keyword::Spawn), false), term(Class::Tag(TokenTag::Semicolon), false)], vec![term(Class::Keyword(Keyword::Spawn), false), term(Class::Tag(TokenTag::Newline), false)], vec![term(Class::Keyword(Keyword::Spawn), false), term(Class::Tag(TokenTag::EqEq), false)], vec![term(Class::Keyword(Keyword::Spawn), false), term(Class::Tag(TokenTag::BangEq), false)], vec![term(Class::Keyword(Keyword::Spawn), false), term(Class::Tag(TokenTag::QuestionQuestion), false)], vec![term(Class::Keyword(Keyword::Spawn), false), term(Class::Tag(TokenTag::Question), false)], vec![term(Class::Keyword(Keyword::Spawn), false), term(Class::Tag(TokenTag::PipeGt), false)], vec![term(Class::Keyword(Keyword::Spawn), false), term(Class::Tag(TokenTag::Plus), false)], vec![term(Class::Keyword(Keyword::Spawn), false), term(Class::Tag(TokenTag::Star), false)], vec![term(Class::Keyword(Keyword::Spawn), false), term(Class::Tag(TokenTag::Percent), false)], vec![term(Class::Keyword(Keyword::Spawn), false), term(Class::Tag(TokenTag::Lt), false)], vec![term(Class::Keyword(Keyword::Spawn), false), term(Class::Tag(TokenTag::Gt), false)], vec![term(Class::Keyword(Keyword::Spawn), false), term(Class::Tag(TokenTag::Le), false)], vec![term(Class::Keyword(Keyword::Spawn), false), term(Class::Tag(TokenTag::Ge), false)], vec![term(Class::Keyword(Keyword::Spawn), false), term(Class::Keyword(Keyword::And), false)], vec![term(Class::Keyword(Keyword::Spawn), false), term(Class::Keyword(Keyword::Or), false)], vec![term(Class::Keyword(Keyword::Spawn), false), term(Class::Tag(TokenTag::Dot), true)], vec![term(Class::Keyword(Keyword::Spawn), false), term(Class::Tag(TokenTag::LBracket), true)]]),
            ]),
            Item::Not(vec![vec![term(Class::Keyword(Keyword::Run), false)]]),
        ]),
        Item::Rule("expression_item"),
    ])
}

fn r68_expression_or_run() -> Item {
    Item::Alt(vec![
        Item::Rule("expression_value"),
        Item::Seq(vec![
            Item::Rule("run_form"),
            Item::Opt(Box::new(Item::Term(term(Class::Tag(TokenTag::Question), false)))),
        ]),
        Item::Seq(vec![
            Item::Rule("run_form"),
            Item::Opt(Box::new(Item::Term(term(Class::Tag(TokenTag::Question), false)))),
            Item::Plus(Box::new(Item::Seq(vec![
                Item::Term(term(Class::Tag(TokenTag::PipeGt), false)),
                Item::Rule("pipe_stage"),
            ]))),
            Item::Opt(Box::new(Item::Seq(vec![
                Item::Term(term(Class::Tag(TokenTag::Question), false)),
                Item::Peek(vec![vec![term(Class::Tag(TokenTag::Newline), false)], vec![term(Class::Tag(TokenTag::Semicolon), false)], vec![term(Class::Tag(TokenTag::Comma), false)], vec![term(Class::Tag(TokenTag::RParen), false)], vec![term(Class::Tag(TokenTag::RBracket), false)], vec![term(Class::Tag(TokenTag::RBrace), false)]]),
            ]))),
        ]),
    ])
}

fn r69_expression() -> Item {
    Item::Seq(vec![
        Item::Rule("logical"),
        Item::Star(Box::new(Item::Seq(vec![
            Item::Term(term(Class::Tag(TokenTag::PipeGt), false)),
            Item::Rule("pipe_stage"),
        ]))),
    ])
}

fn r70_logical() -> Item {
    Item::Seq(vec![
        Item::Rule("conjunction"),
        Item::Star(Box::new(Item::Seq(vec![
            Item::Alt(vec![
                Item::Alt(vec![
                    Item::Term(term(Class::Tag(TokenTag::QuestionQuestion), false)),
                ]),
                Item::Term(term(Class::Keyword(Keyword::Or), false)),
            ]),
            Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
            Item::Rule("conjunction"),
        ]))),
    ])
}

fn r71_conjunction() -> Item {
    Item::Seq(vec![
        Item::Rule("equality"),
        Item::Star(Box::new(Item::Seq(vec![
            Item::Term(term(Class::Keyword(Keyword::And), false)),
            Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
            Item::Rule("equality"),
        ]))),
    ])
}

fn r72_equality() -> Item {
    Item::Alt(vec![
        Item::Rule("ordering"),
        Item::Seq(vec![
            Item::Rule("equality_operand"),
            Item::Star(Box::new(Item::Alt(vec![
                Item::Seq(vec![
                    Item::Alt(vec![
                        Item::Term(term(Class::Tag(TokenTag::EqEq), false)),
                        Item::Term(term(Class::Tag(TokenTag::BangEq), false)),
                    ]),
                    Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
                    Item::Rule("equality_operand"),
                ]),
                Item::Seq(vec![
                    Item::Term(term(Class::Word("is"), false)),
                    Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
                    Item::Rule("test_pattern"),
                ]),
            ]))),
        ]),
    ])
}

fn r73_pipe_stage() -> Item {
    Item::Alt(vec![
        Item::Rule("stream_stage"),
        Item::Rule("value_stage"),
    ])
}

fn r74_value_stage() -> Item {
    Item::Seq(vec![
        Item::Not(vec![vec![term(Class::Word("where"), false)], vec![term(Class::Word("map"), false)], vec![term(Class::Word("par-map"), false)], vec![term(Class::Word("each"), false)], vec![term(Class::Word("batch"), false)], vec![term(Class::Word("sort"), false)], vec![term(Class::Word("sort-by"), false)], vec![term(Class::Word("take"), false)], vec![term(Class::Word("drop"), false)], vec![term(Class::Word("first"), false)], vec![term(Class::Word("last"), false)], vec![term(Class::Word("unique-by"), false)], vec![term(Class::Word("enumerate"), false)], vec![term(Class::Word("zip"), false)], vec![term(Class::Word("range"), false)], vec![term(Class::Word("repeat"), false)], vec![term(Class::Word("tee"), false)], vec![term(Class::Word("sum"), false)], vec![term(Class::Word("min"), false)], vec![term(Class::Word("max"), false)], vec![term(Class::Word("group-by"), false)], vec![term(Class::Word("fold"), false)], vec![term(Class::Word("reduce"), false)], vec![term(Class::Word("flat-map"), false)], vec![term(Class::Word("any"), false)], vec![term(Class::Word("all"), false)], vec![term(Class::Word("shuffle"), false)], vec![term(Class::Word("table"), false), term(Class::Tag(TokenTag::Dot), true), term(Class::Word("print"), true)], vec![term(Class::Word("text"), false), term(Class::Tag(TokenTag::Dot), true), term(Class::Word("lines"), true)], vec![term(Class::Word("bytes"), false), term(Class::Tag(TokenTag::Dot), true), term(Class::Word("chunks"), true)], vec![term(Class::Word("json"), false), term(Class::Tag(TokenTag::Dot), true), term(Class::Word("lines"), true)], vec![term(Class::Word("json"), false), term(Class::Tag(TokenTag::Dot), true), term(Class::Keyword(Keyword::Stream), true)], vec![term(Class::Word("count"), false)], vec![term(Class::Word("collect"), false)], vec![term(Class::Word("reduce-by"), false)]]),
        Item::Rule("stage_expression"),
    ])
}

fn r75_stage_expression() -> Item {
    Item::Rule("logical")
}

fn r76_stream_stage() -> Item {
    Item::Alt(vec![
        Item::Seq(vec![
            Item::Alt(vec![
                Item::Term(term(Class::Word("where"), false)),
                Item::Term(term(Class::Word("map"), false)),
                Item::Term(term(Class::Word("par-map"), false)),
                Item::Term(term(Class::Word("each"), false)),
                Item::Term(term(Class::Word("sort-by"), false)),
                Item::Term(term(Class::Word("unique-by"), false)),
                Item::Term(term(Class::Word("tee"), false)),
                Item::Term(term(Class::Word("group-by"), false)),
                Item::Term(term(Class::Word("flat-map"), false)),
                Item::Term(term(Class::Word("any"), false)),
                Item::Term(term(Class::Word("all"), false)),
            ]),
            Item::Alt(vec![
                Item::Seq(vec![
                    Item::Term(term(Class::Tag(TokenTag::LParen), false)),
                    Item::Rule("call_arguments"),
                    Item::Term(term(Class::Tag(TokenTag::RParen), false)),
                ]),
                Item::Not(vec![vec![term(Class::Tag(TokenTag::LParen), false)]]),
            ]),
            Item::Alt(vec![
                Item::Seq(vec![
                    Item::Rule("block"),
                    Item::Seq(vec![
                        Item::Star(Box::new(Item::Rule("postfix"))),
                        Item::Rule("logical_tail"),
                    ]),
                ]),
                Item::Seq(vec![
                    Item::Not(vec![vec![term(Class::Tag(TokenTag::LBrace), false)]]),
                    Item::Rule("stage_expression"),
                ]),
                Item::Rule("stage_end"),
            ]),
        ]),
        Item::Seq(vec![
            Item::Alt(vec![
                Item::Term(term(Class::Word("batch"), false)),
                Item::Term(term(Class::Word("fold"), false)),
                Item::Term(term(Class::Word("reduce"), false)),
                Item::Term(term(Class::Word("count"), false)),
                Item::Term(term(Class::Word("collect"), false)),
                Item::Term(term(Class::Word("reduce-by"), false)),
            ]),
            Item::Alt(vec![
                Item::Seq(vec![
                    Item::Term(term(Class::Tag(TokenTag::LParen), false)),
                    Item::Rule("call_arguments"),
                    Item::Term(term(Class::Tag(TokenTag::RParen), false)),
                ]),
                Item::Not(vec![vec![term(Class::Tag(TokenTag::LParen), false)]]),
            ]),
            Item::Alt(vec![
                Item::Seq(vec![
                    Item::Rule("block"),
                    Item::Seq(vec![
                        Item::Star(Box::new(Item::Rule("postfix"))),
                        Item::Rule("logical_tail"),
                    ]),
                ]),
                Item::Seq(vec![
                    Item::Not(vec![vec![term(Class::Tag(TokenTag::LBrace), false)]]),
                    Item::Seq(vec![
                        Item::Star(Box::new(Item::Rule("postfix"))),
                        Item::Rule("logical_tail"),
                    ]),
                ]),
            ]),
        ]),
        Item::Seq(vec![
            Item::Alt(vec![
                Item::Term(term(Class::Word("sort"), false)),
                Item::Term(term(Class::Word("take"), false)),
                Item::Term(term(Class::Word("drop"), false)),
                Item::Term(term(Class::Word("first"), false)),
                Item::Term(term(Class::Word("last"), false)),
                Item::Term(term(Class::Word("enumerate"), false)),
                Item::Term(term(Class::Word("zip"), false)),
                Item::Term(term(Class::Word("range"), false)),
                Item::Term(term(Class::Word("repeat"), false)),
                Item::Term(term(Class::Word("sum"), false)),
                Item::Term(term(Class::Word("min"), false)),
                Item::Term(term(Class::Word("max"), false)),
                Item::Term(term(Class::Word("shuffle"), false)),
                Item::Seq(vec![
                    Item::Term(term(Class::Word("table"), false)),
                    Item::Term(term(Class::Tag(TokenTag::Dot), true)),
                    Item::Term(term(Class::Word("print"), true)),
                ]),
                Item::Seq(vec![
                    Item::Term(term(Class::Word("text"), false)),
                    Item::Term(term(Class::Tag(TokenTag::Dot), true)),
                    Item::Term(term(Class::Word("lines"), true)),
                ]),
                Item::Seq(vec![
                    Item::Term(term(Class::Word("bytes"), false)),
                    Item::Term(term(Class::Tag(TokenTag::Dot), true)),
                    Item::Term(term(Class::Word("chunks"), true)),
                ]),
                Item::Seq(vec![
                    Item::Term(term(Class::Word("json"), false)),
                    Item::Term(term(Class::Tag(TokenTag::Dot), true)),
                    Item::Term(term(Class::Word("lines"), true)),
                ]),
                Item::Seq(vec![
                    Item::Term(term(Class::Word("json"), false)),
                    Item::Term(term(Class::Tag(TokenTag::Dot), true)),
                    Item::Term(term(Class::Keyword(Keyword::Stream), true)),
                ]),
            ]),
            Item::Alt(vec![
                Item::Seq(vec![
                    Item::Term(term(Class::Tag(TokenTag::LParen), false)),
                    Item::Rule("call_arguments"),
                    Item::Term(term(Class::Tag(TokenTag::RParen), false)),
                ]),
                Item::Not(vec![vec![term(Class::Tag(TokenTag::LParen), false)]]),
            ]),
            Item::Seq(vec![
                Item::Star(Box::new(Item::Rule("postfix"))),
                Item::Rule("logical_tail"),
            ]),
        ]),
    ])
}

fn r77_equality_tail() -> Item {
    Item::Alt(vec![
        Item::Seq(vec![
            Item::Rule("additive_tail"),
            Item::Alt(vec![
                Item::Term(term(Class::Tag(TokenTag::Lt), false)),
                Item::Term(term(Class::Tag(TokenTag::Le), false)),
                Item::Term(term(Class::Tag(TokenTag::Gt), false)),
                Item::Term(term(Class::Tag(TokenTag::Ge), false)),
            ]),
            Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
            Item::Rule("additive"),
        ]),
        Item::Seq(vec![
            Item::Rule("additive_tail"),
            Item::Star(Box::new(Item::Seq(vec![
                Item::Alt(vec![
                    Item::Term(term(Class::Keyword(Keyword::In), false)),
                    Item::Seq(vec![
                        Item::Term(term(Class::Keyword(Keyword::Not), false)),
                        Item::Term(term(Class::Keyword(Keyword::In), false)),
                    ]),
                ]),
                Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
                Item::Rule("additive"),
            ]))),
            Item::Star(Box::new(Item::Alt(vec![
                Item::Seq(vec![
                    Item::Alt(vec![
                        Item::Term(term(Class::Tag(TokenTag::EqEq), false)),
                        Item::Term(term(Class::Tag(TokenTag::BangEq), false)),
                    ]),
                    Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
                    Item::Rule("equality_operand"),
                ]),
                Item::Seq(vec![
                    Item::Term(term(Class::Word("is"), false)),
                    Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
                    Item::Rule("test_pattern"),
                ]),
            ]))),
        ]),
    ])
}

fn r78_conjunction_tail() -> Item {
    Item::Seq(vec![
        Item::Rule("equality_tail"),
        Item::Star(Box::new(Item::Seq(vec![
            Item::Term(term(Class::Keyword(Keyword::And), false)),
            Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
            Item::Rule("equality"),
        ]))),
    ])
}

fn r79_logical_tail() -> Item {
    Item::Seq(vec![
        Item::Rule("conjunction_tail"),
        Item::Star(Box::new(Item::Seq(vec![
            Item::Alt(vec![
                Item::Alt(vec![
                    Item::Term(term(Class::Tag(TokenTag::QuestionQuestion), false)),
                ]),
                Item::Term(term(Class::Keyword(Keyword::Or), false)),
            ]),
            Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
            Item::Rule("conjunction"),
        ]))),
    ])
}

fn r80_equality_operand() -> Item {
    Item::Alt(vec![
        Item::Rule("membership"),
        Item::Rule("additive"),
    ])
}

fn r81_ordering() -> Item {
    Item::Seq(vec![
        Item::Rule("additive"),
        Item::Alt(vec![
            Item::Term(term(Class::Tag(TokenTag::Lt), false)),
            Item::Term(term(Class::Tag(TokenTag::Le), false)),
            Item::Term(term(Class::Tag(TokenTag::Gt), false)),
            Item::Term(term(Class::Tag(TokenTag::Ge), false)),
        ]),
        Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
        Item::Rule("additive"),
    ])
}

fn r82_membership() -> Item {
    Item::Seq(vec![
        Item::Rule("additive"),
        Item::Plus(Box::new(Item::Seq(vec![
            Item::Alt(vec![
                Item::Term(term(Class::Keyword(Keyword::In), false)),
                Item::Seq(vec![
                    Item::Term(term(Class::Keyword(Keyword::Not), false)),
                    Item::Term(term(Class::Keyword(Keyword::In), false)),
                ]),
            ]),
            Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
            Item::Rule("additive"),
        ]))),
    ])
}

fn r83_additive() -> Item {
    Item::Seq(vec![
        Item::Rule("multiplicative"),
        Item::Star(Box::new(Item::Seq(vec![
            Item::Alt(vec![
                Item::Term(term(Class::Tag(TokenTag::Plus), false)),
                Item::Term(term(Class::Tag(TokenTag::Minus), false)),
                Item::Term(term(Class::Tag(TokenTag::Pipe), false)),
            ]),
            Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
            Item::Rule("multiplicative"),
        ]))),
    ])
}

fn r84_multiplicative() -> Item {
    Item::Seq(vec![
        Item::Rule("conversion"),
        Item::Star(Box::new(Item::Seq(vec![
            Item::Alt(vec![
                Item::Term(term(Class::Tag(TokenTag::Star), false)),
                Item::Term(term(Class::Tag(TokenTag::Slash), false)),
                Item::Term(term(Class::Tag(TokenTag::Percent), false)),
                Item::Term(term(Class::Tag(TokenTag::Amp), false)),
            ]),
            Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
            Item::Rule("conversion"),
        ]))),
    ])
}

fn r85_conversion() -> Item {
    Item::Seq(vec![
        Item::Rule("unary"),
        Item::Rule("conversion_tail"),
    ])
}

fn r86_conversion_tail() -> Item {
    Item::Star(Box::new(Item::Seq(vec![
        Item::Term(term(Class::Word("as"), false)),
        Item::Rule("conversion_type"),
    ])))
}

fn r87_unary() -> Item {
    Item::Alt(vec![
        Item::Seq(vec![
            Item::Term(term(Class::Keyword(Keyword::Try), false)),
            Item::Not(vec![vec![term(Class::Tag(TokenTag::LBrace), false)], vec![term(Class::Keyword(Keyword::Run), false)]]),
            Item::Rule("unary"),
        ]),
        Item::Seq(vec![
            Item::Alt(vec![
                Item::Term(term(Class::Tag(TokenTag::Bang), false)),
                Item::Term(term(Class::Tag(TokenTag::Minus), false)),
            ]),
            Item::Rule("unary"),
        ]),
        Item::Seq(vec![
            Item::Rule("primary"),
            Item::Star(Box::new(Item::Rule("postfix"))),
        ]),
    ])
}

fn r88_postfix() -> Item {
    Item::Alt(vec![
        Item::Seq(vec![
            Item::Term(term(Class::Tag(TokenTag::Dot), false)),
            Item::Rule("member_access"),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Tag(TokenTag::Question), false)),
            Item::Term(term(Class::Tag(TokenTag::Dot), true)),
            Item::Rule("member_access"),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Tag(TokenTag::LBracket), false)),
            Item::Rule("index"),
            Item::Term(term(Class::Tag(TokenTag::RBracket), false)),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Tag(TokenTag::Question), true)),
            Item::Term(term(Class::Tag(TokenTag::LBracket), true)),
            Item::Rule("index"),
            Item::Term(term(Class::Tag(TokenTag::RBracket), false)),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Tag(TokenTag::LParen), false)),
            Item::Rule("call_arguments"),
            Item::Term(term(Class::Tag(TokenTag::RParen), false)),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Tag(TokenTag::Question), true)),
        ]),
    ])
}

fn r89_member_access() -> Item {
    Item::Alt(vec![
        Item::Seq(vec![
            Item::Alt(vec![
                Item::Term(term(Class::Word("require"), false)),
                Item::Term(term(Class::Word("require_exact"), false)),
                Item::Term(term(Class::Word("require_stripped"), false)),
            ]),
            Item::Term(term(Class::Tag(TokenTag::LParen), false)),
            Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
            Item::Opt(Box::new(Item::Rule("type_expr"))),
            Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
            Item::Term(term(Class::Tag(TokenTag::RParen), false)),
        ]),
        Item::Term(term(Class::Member, false)),
    ])
}

fn r90_index() -> Item {
    Item::Alt(vec![
        Item::Seq(vec![
            Item::Seq(vec![
                Item::Term(term(Class::Tag(TokenTag::Dot), false)),
                Item::Term(term(Class::Tag(TokenTag::Dot), true)),
            ]),
            Item::Opt(Box::new(Item::Rule("expression_item"))),
        ]),
        Item::Seq(vec![
            Item::Rule("expression_item"),
            Item::Opt(Box::new(Item::Seq(vec![
                Item::Seq(vec![
                    Item::Term(term(Class::Tag(TokenTag::Dot), false)),
                    Item::Term(term(Class::Tag(TokenTag::Dot), true)),
                ]),
                Item::Opt(Box::new(Item::Rule("expression_item"))),
            ]))),
        ]),
    ])
}

fn r91_call_arguments() -> Item {
    Item::List { item: Box::new(Item::Rule("argument")), lines: true, min_one: false }
}

fn r92_argument() -> Item {
    Item::Alt(vec![
        Item::Seq(vec![
            Item::Seq(vec![
                Item::Term(term(Class::Tag(TokenTag::Dot), false)),
                Item::Term(term(Class::Tag(TokenTag::Dot), true)),
                Item::Term(term(Class::Tag(TokenTag::Dot), true)),
            ]),
            Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
            Item::Rule("expression"),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Tag(TokenTag::At), false)),
            Item::Rule("expression"),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Label, false)),
            Item::Term(term(Class::Tag(TokenTag::Colon), false)),
            Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
            Item::Rule("expression_item"),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Tag(TokenTag::Ident), false)),
            Item::Term(term(Class::Tag(TokenTag::Colon), false)),
        ]),
        Item::Rule("expression_item"),
    ])
}

fn r93_expression_item() -> Item {
    Item::Seq(vec![
        Item::Rule("expression"),
        Item::Opt(Box::new(Item::Seq(vec![
            Item::Term(term(Class::Tag(TokenTag::Question), false)),
            Item::Peek(vec![vec![term(Class::Tag(TokenTag::Newline), false)], vec![term(Class::Tag(TokenTag::Semicolon), false)], vec![term(Class::Tag(TokenTag::Comma), false)], vec![term(Class::Tag(TokenTag::RParen), false)], vec![term(Class::Tag(TokenTag::RBracket), false)], vec![term(Class::Tag(TokenTag::RBrace), false)]]),
        ]))),
    ])
}

fn r94_primary() -> Item {
    Item::Alt(vec![
        Item::Rule("literal"),
        Item::Seq(vec![
            Item::Not(vec![vec![term(Class::Word("collect"), false), term(Class::Tag(TokenTag::LBrace), false)]]),
            Item::Not(vec![vec![term(Class::Word("codec"), false), term(Class::Tag(TokenTag::Dot), false), term(Class::Word("decode_as"), false), term(Class::Tag(TokenTag::LParen), false)], vec![term(Class::Word("codec"), false), term(Class::Tag(TokenTag::Dot), false), term(Class::Word("read_as"), false), term(Class::Tag(TokenTag::LParen), false)]]),
            Item::NotContextScope,
            Item::Term(term(Class::Tag(TokenTag::Ident), false)),
        ]),
        Item::Rule("codec_schema_call"),
        Item::Rule("collect_expression"),
        Item::Rule("list_literal"),
        Item::Rule("record_literal"),
        Item::Rule("map_comprehension"),
        Item::Rule("block"),
        Item::Seq(vec![
            Item::Term(term(Class::Tag(TokenTag::LParen), false)),
            Item::Term(term(Class::Tag(TokenTag::RParen), false)),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Tag(TokenTag::LParen), false)),
            Item::Group(Box::new(Item::Seq(vec![
                Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
                Item::Rule("expression_item"),
                Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
            ]))),
            Item::Term(term(Class::Tag(TokenTag::RParen), false)),
        ]),
        Item::Rule("if_expression"),
        Item::Rule("match_expression"),
        Item::Seq(vec![
            Item::Term(term(Class::Keyword(Keyword::Loop), false)),
            Item::Rule("block"),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Keyword(Keyword::Try), false)),
            Item::Rule("block"),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Keyword(Keyword::Try), false)),
            Item::Rule("run_form"),
            Item::Not(vec![vec![term(Class::Tag(TokenTag::Question), false)]]),
            Item::Rule("run_end"),
        ]),
        Item::Rule("retry_expression"),
        Item::Seq(vec![
            Item::Rule("run_form"),
            Item::Not(vec![vec![term(Class::Tag(TokenTag::Question), false), term(Class::Tag(TokenTag::LParen), false)], vec![term(Class::Tag(TokenTag::Question), false), term(Class::Tag(TokenTag::LBracket), false)]]),
            Item::Alt(vec![
                Item::Seq(vec![
                    Item::Term(term(Class::Tag(TokenTag::Question), false)),
                    Item::Peek(vec![vec![term(Class::Tag(TokenTag::PipeGt), false)]]),
                ]),
                Item::Rule("run_end"),
            ]),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Keyword(Keyword::Spawn), false)),
            Item::Alt(vec![
                Item::Seq(vec![
                    Item::Rule("run_form"),
                    Item::Not(vec![vec![term(Class::Tag(TokenTag::Question), false), term(Class::Tag(TokenTag::LParen), false), term(Class::Tag(TokenTag::RParen), false)], vec![term(Class::Tag(TokenTag::Question), false), term(Class::Tag(TokenTag::LBracket), false)]]),
                    Item::Rule("run_end"),
                ]),
                Item::Seq(vec![
                    Item::Not(vec![vec![term(Class::Keyword(Keyword::Run), false)], vec![term(Class::Tag(TokenTag::Dot), true)], vec![term(Class::Tag(TokenTag::LBracket), true)]]),
                    Item::Rule("operand"),
                ]),
            ]),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Keyword(Keyword::Wait), false)),
            Item::Rule("operand"),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Word("ctx"), false)),
            Item::Line(Box::new(Item::Rule("condition_expression"))),
            Item::Rule("block"),
        ]),
        Item::Rule("context_scope"),
        Item::Rule("tempdir_scope"),
        Item::Rule("within_scope"),
        Item::Rule("resource_scope"),
        Item::Rule("item_expression"),
        Item::Rule("contextual_name_use"),
    ])
}

fn r95_contextual_name() -> Item {
    Item::Alt(vec![
        Item::Term(term(Class::Keyword(Keyword::Run), false)),
        Item::Term(term(Class::Keyword(Keyword::Stream), false)),
        Item::Term(term(Class::Keyword(Keyword::Type), false)),
        Item::Term(term(Class::Keyword(Keyword::Match), false)),
        Item::Term(term(Class::Keyword(Keyword::Retry), false)),
        Item::Term(term(Class::Keyword(Keyword::Loop), false)),
        Item::Term(term(Class::Keyword(Keyword::Spawn), false)),
    ])
}

fn r96_binding_name() -> Item {
    Item::Alt(vec![
        Item::Term(term(Class::Tag(TokenTag::Ident), false)),
        Item::Rule("contextual_name"),
    ])
}

fn r97_contextual_name_use() -> Item {
    Item::Alt(vec![
        Item::Seq(vec![
            Item::Not(vec![vec![term(Class::Keyword(Keyword::Run), false), term(Class::Tag(TokenTag::Dot), true), term(Class::Word("status"), true)], vec![term(Class::Keyword(Keyword::Run), false), term(Class::Tag(TokenTag::Dot), true), term(Class::Word("text"), true)], vec![term(Class::Keyword(Keyword::Run), false), term(Class::Tag(TokenTag::Dot), true), term(Class::Word("bytes"), true)], vec![term(Class::Keyword(Keyword::Run), false), term(Class::Tag(TokenTag::Dot), true), term(Class::Word("capture"), true)], vec![term(Class::Keyword(Keyword::Run), false), term(Class::Tag(TokenTag::Dot), true), term(Class::Keyword(Keyword::Stream), true)], vec![term(Class::Keyword(Keyword::Run), false), term(Class::Tag(TokenTag::Dot), true), term(Class::Word("builtin"), true)]]),
            Item::Term(term(Class::Keyword(Keyword::Run), false)),
            Item::Peek(vec![vec![term(Class::Tag(TokenTag::RParen), false)], vec![term(Class::Tag(TokenTag::RBracket), false)], vec![term(Class::Tag(TokenTag::RBrace), false)], vec![term(Class::Tag(TokenTag::Comma), false)], vec![term(Class::Tag(TokenTag::Semicolon), false)], vec![term(Class::Tag(TokenTag::Newline), false)], vec![term(Class::Tag(TokenTag::EqEq), false)], vec![term(Class::Tag(TokenTag::BangEq), false)], vec![term(Class::Tag(TokenTag::QuestionQuestion), false)], vec![term(Class::Tag(TokenTag::Question), false)], vec![term(Class::Tag(TokenTag::PipeGt), false)], vec![term(Class::Tag(TokenTag::Plus), false)], vec![term(Class::Tag(TokenTag::Star), false)], vec![term(Class::Tag(TokenTag::Percent), false)], vec![term(Class::Tag(TokenTag::Lt), false)], vec![term(Class::Tag(TokenTag::Gt), false)], vec![term(Class::Tag(TokenTag::Le), false)], vec![term(Class::Tag(TokenTag::Ge), false)], vec![term(Class::Keyword(Keyword::And), false)], vec![term(Class::Keyword(Keyword::Or), false)], vec![term(Class::Tag(TokenTag::Dot), true)]]),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Keyword(Keyword::Retry), false)),
            Item::Peek(vec![vec![term(Class::Tag(TokenTag::RParen), false)], vec![term(Class::Tag(TokenTag::RBracket), false)], vec![term(Class::Tag(TokenTag::RBrace), false)], vec![term(Class::Tag(TokenTag::Comma), false)], vec![term(Class::Tag(TokenTag::Semicolon), false)], vec![term(Class::Tag(TokenTag::Newline), false)], vec![term(Class::Tag(TokenTag::EqEq), false)], vec![term(Class::Tag(TokenTag::BangEq), false)], vec![term(Class::Tag(TokenTag::QuestionQuestion), false)], vec![term(Class::Tag(TokenTag::Question), false)], vec![term(Class::Tag(TokenTag::PipeGt), false)], vec![term(Class::Tag(TokenTag::Plus), false)], vec![term(Class::Tag(TokenTag::Star), false)], vec![term(Class::Tag(TokenTag::Percent), false)], vec![term(Class::Tag(TokenTag::Lt), false)], vec![term(Class::Tag(TokenTag::Gt), false)], vec![term(Class::Tag(TokenTag::Le), false)], vec![term(Class::Tag(TokenTag::Ge), false)], vec![term(Class::Keyword(Keyword::And), false)], vec![term(Class::Keyword(Keyword::Or), false)], vec![term(Class::Tag(TokenTag::Dot), true)]]),
        ]),
        Item::Seq(vec![
            Item::Alt(vec![
                Item::Term(term(Class::Keyword(Keyword::Stream), false)),
                Item::Term(term(Class::Keyword(Keyword::Type), false)),
                Item::Term(term(Class::Keyword(Keyword::Match), false)),
                Item::Term(term(Class::Keyword(Keyword::Loop), false)),
                Item::Term(term(Class::Keyword(Keyword::Spawn), false)),
            ]),
            Item::Peek(vec![vec![term(Class::Tag(TokenTag::RParen), false)], vec![term(Class::Tag(TokenTag::RBracket), false)], vec![term(Class::Tag(TokenTag::RBrace), false)], vec![term(Class::Tag(TokenTag::Comma), false)], vec![term(Class::Tag(TokenTag::Semicolon), false)], vec![term(Class::Tag(TokenTag::Newline), false)], vec![term(Class::Tag(TokenTag::EqEq), false)], vec![term(Class::Tag(TokenTag::BangEq), false)], vec![term(Class::Tag(TokenTag::QuestionQuestion), false)], vec![term(Class::Tag(TokenTag::Question), false)], vec![term(Class::Tag(TokenTag::PipeGt), false)], vec![term(Class::Tag(TokenTag::Plus), false)], vec![term(Class::Tag(TokenTag::Star), false)], vec![term(Class::Tag(TokenTag::Percent), false)], vec![term(Class::Tag(TokenTag::Lt), false)], vec![term(Class::Tag(TokenTag::Gt), false)], vec![term(Class::Tag(TokenTag::Le), false)], vec![term(Class::Tag(TokenTag::Ge), false)], vec![term(Class::Keyword(Keyword::And), false)], vec![term(Class::Keyword(Keyword::Or), false)], vec![term(Class::Tag(TokenTag::Dot), true)], vec![term(Class::Tag(TokenTag::LBracket), true)]]),
        ]),
    ])
}

fn r98_codec_schema_call() -> Item {
    Item::Alt(vec![
        Item::Seq(vec![
            Item::Term(term(Class::Word("codec"), false)),
            Item::Term(term(Class::Tag(TokenTag::Dot), false)),
            Item::Term(term(Class::Word("decode_as"), false)),
            Item::Term(term(Class::Tag(TokenTag::LParen), false)),
            Item::Group(Box::new(Item::Seq(vec![
                Item::Seq(vec![
                    Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
                    Item::Not(vec![vec![term(Class::Tag(TokenTag::At), false)], vec![term(Class::Tag(TokenTag::Dot), false)]]),
                    Item::Opt(Box::new(Item::Seq(vec![
                        Item::Term(term(Class::Word("format"), false)),
                        Item::Term(term(Class::Tag(TokenTag::Colon), false)),
                        Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
                    ]))),
                    Item::Rule("expression_item"),
                    Item::Term(term(Class::Tag(TokenTag::Comma), false)),
                ]),
                Item::Seq(vec![
                    Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
                    Item::Not(vec![vec![term(Class::Tag(TokenTag::At), false)], vec![term(Class::Tag(TokenTag::Dot), false)]]),
                    Item::Opt(Box::new(Item::Seq(vec![
                        Item::Term(term(Class::Word("text"), false)),
                        Item::Term(term(Class::Tag(TokenTag::Colon), false)),
                        Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
                    ]))),
                    Item::Rule("expression_item"),
                    Item::Term(term(Class::Tag(TokenTag::Comma), false)),
                ]),
                Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
                Item::Rule("type_expr"),
                Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
            ]))),
            Item::Term(term(Class::Tag(TokenTag::RParen), false)),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Word("codec"), false)),
            Item::Term(term(Class::Tag(TokenTag::Dot), false)),
            Item::Term(term(Class::Word("read_as"), false)),
            Item::Term(term(Class::Tag(TokenTag::LParen), false)),
            Item::Group(Box::new(Item::Seq(vec![
                Item::Seq(vec![
                    Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
                    Item::Not(vec![vec![term(Class::Tag(TokenTag::At), false)], vec![term(Class::Tag(TokenTag::Dot), false)]]),
                    Item::Opt(Box::new(Item::Seq(vec![
                        Item::Term(term(Class::Word("format"), false)),
                        Item::Term(term(Class::Tag(TokenTag::Colon), false)),
                        Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
                    ]))),
                    Item::Rule("expression_item"),
                    Item::Term(term(Class::Tag(TokenTag::Comma), false)),
                ]),
                Item::Seq(vec![
                    Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
                    Item::Not(vec![vec![term(Class::Tag(TokenTag::At), false)], vec![term(Class::Tag(TokenTag::Dot), false)]]),
                    Item::Opt(Box::new(Item::Seq(vec![
                        Item::Term(term(Class::Word("path"), false)),
                        Item::Term(term(Class::Tag(TokenTag::Colon), false)),
                        Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
                    ]))),
                    Item::Rule("expression_item"),
                    Item::Term(term(Class::Tag(TokenTag::Comma), false)),
                ]),
                Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
                Item::Rule("type_expr"),
                Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
            ]))),
            Item::Term(term(Class::Tag(TokenTag::RParen), false)),
        ]),
    ])
}

fn r99_literal() -> Item {
    Item::Alt(vec![
        Item::Term(term(Class::Keyword(Keyword::Null), false)),
        Item::Term(term(Class::Keyword(Keyword::True), false)),
        Item::Term(term(Class::Keyword(Keyword::False), false)),
        Item::Term(term(Class::Tag(TokenTag::Int), false)),
        Item::Term(term(Class::Tag(TokenTag::Float), false)),
        Item::Term(term(Class::Tag(TokenTag::Duration), false)),
        Item::Term(term(Class::Tag(TokenTag::String), false)),
        Item::Term(term(Class::Tag(TokenTag::FmtString), false)),
        Item::Term(term(Class::Tag(TokenTag::Regex), false)),
        Item::Term(term(Class::Tag(TokenTag::Bytes), false)),
        Item::Term(term(Class::Tag(TokenTag::PathString), false)),
        Item::Term(term(Class::Tag(TokenTag::PathFmtString), false)),
        Item::Term(term(Class::Tag(TokenTag::GlobString), false)),
        Item::Term(term(Class::Tag(TokenTag::EnvString), false)),
    ])
}

fn r100_list_literal() -> Item {
    Item::Alt(vec![
        Item::Seq(vec![
            Item::Term(term(Class::Tag(TokenTag::LBracket), false)),
            Item::List { item: Box::new(Item::Seq(vec![
                    Item::Opt(Box::new(Item::Seq(vec![
                        Item::Term(term(Class::Tag(TokenTag::At), false)),
                        Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
                    ]))),
                    Item::Rule("expression_item"),
                ])), lines: true, min_one: false },
            Item::Term(term(Class::Tag(TokenTag::RBracket), false)),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Tag(TokenTag::LBracket), false)),
            Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
            Item::Rule("expression"),
            Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
            Item::Rule("comprehension"),
            Item::Term(term(Class::Tag(TokenTag::RBracket), false)),
        ]),
    ])
}

fn r101_comprehension() -> Item {
    Item::Seq(vec![
        Item::Term(term(Class::Keyword(Keyword::For), false)),
        Item::Rule("loop_target"),
        Item::Term(term(Class::Keyword(Keyword::In), false)),
        Item::Rule("expression"),
        Item::Star(Box::new(Item::Seq(vec![
            Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
            Item::Alt(vec![
                Item::Seq(vec![
                    Item::Term(term(Class::Keyword(Keyword::For), false)),
                    Item::Rule("loop_target"),
                    Item::Term(term(Class::Keyword(Keyword::In), false)),
                    Item::Rule("expression"),
                ]),
                Item::Seq(vec![
                    Item::Term(term(Class::Keyword(Keyword::If), false)),
                    Item::Rule("expression"),
                ]),
            ]),
        ]))),
        Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
    ])
}

fn r102_record_literal() -> Item {
    Item::Seq(vec![
        Item::Term(term(Class::Tag(TokenTag::LBrace), false)),
        Item::List { item: Box::new(Item::Rule("record_field")), lines: true, min_one: false },
        Item::Term(term(Class::Tag(TokenTag::RBrace), false)),
    ])
}

fn r103_record_field() -> Item {
    Item::Alt(vec![
        Item::Seq(vec![
            Item::Seq(vec![
                Item::Term(term(Class::Tag(TokenTag::Dot), false)),
                Item::Term(term(Class::Tag(TokenTag::Dot), true)),
                Item::Term(term(Class::Tag(TokenTag::Dot), true)),
            ]),
            Item::Rule("expression"),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Tag(TokenTag::LBracket), false)),
            Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
            Item::Rule("expression"),
            Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
            Item::Term(term(Class::Tag(TokenTag::RBracket), false)),
            Item::Term(term(Class::Tag(TokenTag::Colon), false)),
            Item::Rule("expression_item"),
        ]),
        Item::Seq(vec![
            Item::Alt(vec![
                Item::Term(term(Class::Label, false)),
                Item::Term(term(Class::QuotedKey, false)),
            ]),
            Item::Star(Box::new(Item::Seq(vec![
                Item::Term(term(Class::Tag(TokenTag::Dot), false)),
                Item::Term(term(Class::Label, false)),
            ]))),
            Item::Term(term(Class::Tag(TokenTag::Colon), false)),
            Item::Rule("expression_item"),
        ]),
        Item::Term(term(Class::Tag(TokenTag::Ident), false)),
    ])
}

fn r104_map_comprehension() -> Item {
    Item::Seq(vec![
        Item::Term(term(Class::Tag(TokenTag::LBrace), false)),
        Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
        Item::Alt(vec![
            Item::Seq(vec![
                Item::Term(term(Class::Tag(TokenTag::LBracket), false)),
                Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
                Item::Rule("expression"),
                Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
                Item::Term(term(Class::Tag(TokenTag::RBracket), false)),
            ]),
            Item::Seq(vec![
                Item::Alt(vec![
                    Item::Term(term(Class::Label, false)),
                    Item::Term(term(Class::Tag(TokenTag::String), false)),
                ]),
                Item::Star(Box::new(Item::Seq(vec![
                    Item::Term(term(Class::Tag(TokenTag::Dot), false)),
                    Item::Term(term(Class::Label, false)),
                ]))),
            ]),
        ]),
        Item::Term(term(Class::Tag(TokenTag::Colon), false)),
        Item::Rule("expression"),
        Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
        Item::Rule("comprehension"),
        Item::Term(term(Class::Tag(TokenTag::RBrace), false)),
    ])
}

fn r105_if_expression() -> Item {
    Item::Seq(vec![
        Item::Term(term(Class::Keyword(Keyword::If), false)),
        Item::Rule("condition"),
        Item::Rule("block"),
        Item::Star(Box::new(Item::Seq(vec![
            Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
            Item::Term(term(Class::Keyword(Keyword::Else), false)),
            Item::Term(term(Class::Keyword(Keyword::If), false)),
            Item::Rule("condition"),
            Item::Rule("block"),
        ]))),
        Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
        Item::Term(term(Class::Keyword(Keyword::Else), false)),
        Item::Rule("block"),
    ])
}

fn r106_match_expression() -> Item {
    Item::Seq(vec![
        Item::Term(term(Class::Keyword(Keyword::Match), false)),
        Item::Not(vec![vec![term(Class::Tag(TokenTag::Dot), true)], vec![term(Class::Tag(TokenTag::LBracket), true)]]),
        Item::Rule("condition_expression"),
        Item::Term(term(Class::Tag(TokenTag::LBrace), false)),
        Item::Star(Box::new(Item::Alt(vec![
            Item::Rule("separator"),
            Item::Seq(vec![
                Item::Rule("match_expression_arm"),
                Item::Alt(vec![
                    Item::Term(term(Class::Tag(TokenTag::Comma), false)),
                    Item::Rule("separator"),
                ]),
            ]),
        ]))),
        Item::Opt(Box::new(Item::Alt(vec![
            Item::Rule("match_expression_arm"),
            Item::Seq(vec![
                Item::Rule("else_arm_head"),
                Item::Rule("arm_value"),
                Item::Opt(Box::new(Item::Term(term(Class::Tag(TokenTag::Comma), false)))),
                Item::Star(Box::new(Item::Rule("separator"))),
            ]),
        ]))),
        Item::Term(term(Class::Tag(TokenTag::RBrace), false)),
    ])
}

fn r107_match_expression_arm() -> Item {
    Item::Seq(vec![
        Item::Rule("arm_head"),
        Item::Rule("arm_value"),
    ])
}

fn r108_arm_value() -> Item {
    Item::Alt(vec![
        Item::Rule("block"),
        Item::Seq(vec![
            Item::Not(vec![vec![term(Class::Tag(TokenTag::LBrace), false)]]),
            Item::Rule("expression_item"),
        ]),
        Item::Seq(vec![
            Item::Rule("record_expression"),
            Item::Opt(Box::new(Item::Term(term(Class::Tag(TokenTag::Question), false)))),
        ]),
    ])
}

fn r109_record_expression() -> Item {
    Item::Seq(vec![
        Item::Alt(vec![
            Item::Rule("record_literal"),
            Item::Rule("map_comprehension"),
        ]),
        Item::Star(Box::new(Item::Rule("postfix"))),
        Item::Rule("logical_tail"),
        Item::Star(Box::new(Item::Seq(vec![
            Item::Term(term(Class::Tag(TokenTag::PipeGt), false)),
            Item::Rule("pipe_stage"),
        ]))),
    ])
}

fn r110_retry_expression() -> Item {
    Item::Seq(vec![
        Item::Term(term(Class::Keyword(Keyword::Retry), false)),
        Item::Alt(vec![
            Item::Seq(vec![
                Item::Term(term(Class::Tag(TokenTag::LBracket), false)),
                Item::List { item: Box::new(Item::Rule("expression")), lines: true, min_one: false },
                Item::Term(term(Class::Tag(TokenTag::RBracket), false)),
            ]),
            Item::Seq(vec![
                Item::Term(term(Class::Keyword(Keyword::Backoff), false)),
                Item::Rule("backoff_range"),
                Item::Term(term(Class::Keyword(Keyword::Within), false)),
                Item::Rule("head_duration"),
            ]),
        ]),
        Item::Opt(Box::new(Item::Seq(vec![
            Item::Term(term(Class::Word("on"), false)),
            Item::Term(term(Class::Tag(TokenTag::LParen), false)),
            Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
            Item::Rule("pattern"),
            Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
            Item::Term(term(Class::Tag(TokenTag::RParen), false)),
            Item::Star(Box::new(Item::Seq(vec![
                Item::Term(term(Class::Word("as"), false)),
                Item::Term(term(Class::Tag(TokenTag::Ident), false)),
            ]))),
        ]))),
        Item::Rule("block"),
    ])
}

fn r111_operand() -> Item {
    Item::Seq(vec![
        Item::Alt(vec![
            Item::Seq(vec![
                Item::Alt(vec![
                    Item::Term(term(Class::Tag(TokenTag::Bang), false)),
                    Item::Term(term(Class::Tag(TokenTag::Minus), false)),
                ]),
                Item::Rule("unary"),
            ]),
            Item::Seq(vec![
                Item::Rule("primary"),
                Item::Star(Box::new(Item::Alt(vec![
                    Item::Seq(vec![
                        Item::Term(term(Class::Tag(TokenTag::Dot), true)),
                        Item::Term(term(Class::Member, false)),
                    ]),
                    Item::Seq(vec![
                        Item::Term(term(Class::Tag(TokenTag::LBracket), true)),
                        Item::Rule("index"),
                        Item::Term(term(Class::Tag(TokenTag::RBracket), false)),
                    ]),
                    Item::Seq(vec![
                        Item::Term(term(Class::Tag(TokenTag::LParen), true)),
                        Item::Rule("call_arguments"),
                        Item::Term(term(Class::Tag(TokenTag::RParen), false)),
                    ]),
                ]))),
            ]),
        ]),
        Item::Not(vec![vec![term(Class::Tag(TokenTag::Dot), false), term(Class::Member, false)], vec![term(Class::Tag(TokenTag::LBracket), false)], vec![term(Class::Tag(TokenTag::LParen), false)]]),
    ])
}

fn r112_context_scope() -> Item {
    Item::Seq(vec![
        Item::Alt(vec![
            Item::Term(term(Class::Word("cd"), false)),
            Item::Term(term(Class::Word("env"), false)),
        ]),
        Item::Term(term(Class::Tag(TokenTag::LParen), false)),
        Item::Rule("expression"),
        Item::Term(term(Class::Tag(TokenTag::RParen), false)),
        Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
        Item::Rule("block"),
    ])
}

fn r113_within_scope() -> Item {
    Item::Seq(vec![
        Item::Term(term(Class::Keyword(Keyword::Within), false)),
        Item::Alt(vec![
            Item::Term(term(Class::Tag(TokenTag::Duration), false)),
            Item::Seq(vec![
                Item::Term(term(Class::Tag(TokenTag::Ident), false)),
                Item::Star(Box::new(Item::Seq(vec![
                    Item::Term(term(Class::Tag(TokenTag::Dot), false)),
                    Item::Term(term(Class::Tag(TokenTag::Ident), false)),
                ]))),
            ]),
        ]),
        Item::Rule("block"),
    ])
}

fn r114_collect_expression() -> Item {
    Item::Seq(vec![
        Item::Term(term(Class::Word("collect"), false)),
        Item::Rule("block"),
    ])
}

fn r115_head_duration() -> Item {
    Item::Alt(vec![
        Item::Term(term(Class::Tag(TokenTag::Duration), false)),
        Item::Seq(vec![
            Item::Term(term(Class::Tag(TokenTag::Ident), false)),
            Item::Star(Box::new(Item::Seq(vec![
                Item::Term(term(Class::Tag(TokenTag::Dot), false)),
                Item::Term(term(Class::Tag(TokenTag::Ident), false)),
            ]))),
        ]),
    ])
}

fn r116_backoff_range() -> Item {
    Item::Seq(vec![
        Item::Rule("head_duration"),
        Item::Term(term(Class::Tag(TokenTag::Dot), false)),
        Item::Term(term(Class::Tag(TokenTag::Dot), true)),
        Item::Rule("head_duration"),
    ])
}

fn r117_tempdir_scope() -> Item {
    Item::Seq(vec![
        Item::Term(term(Class::Word("tempdir"), false)),
        Item::Term(term(Class::Tag(TokenTag::Ident), false)),
        Item::Opt(Box::new(Item::Seq(vec![
            Item::Term(term(Class::Word("at"), false)),
            Item::Rule("condition_expression"),
        ]))),
        Item::Term(term(Class::Tag(TokenTag::LBrace), false)),
        Item::Star(Box::new(Item::Rule("separator"))),
        Item::Rule("statements"),
        Item::Term(term(Class::Tag(TokenTag::RBrace), false)),
    ])
}

fn r118_resource_scope() -> Item {
    Item::Seq(vec![
        Item::Term(term(Class::Keyword(Keyword::With), false)),
        Item::List { item: Box::new(Item::Seq(vec![
                Item::Term(term(Class::Tag(TokenTag::Ident), false)),
                Item::Term(term(Class::Tag(TokenTag::Equals), false)),
                Item::Rule("condition_expression"),
            ])), lines: true, min_one: true },
        Item::Rule("block"),
    ])
}

fn r119_item_expression() -> Item {
    Item::Seq(vec![
        Item::Term(term(Class::Tag(TokenTag::Dot), false)),
        Item::Alt(vec![
            Item::Term(term(Class::Member, false)),
            Item::Not(vec![vec![term(Class::Member, false)], vec![term(Class::Tag(TokenTag::Dot), false)]]),
        ]),
    ])
}

fn r120_multiplicative_tail() -> Item {
    Item::Seq(vec![
        Item::Rule("conversion_tail"),
        Item::Star(Box::new(Item::Seq(vec![
            Item::Alt(vec![
                Item::Term(term(Class::Tag(TokenTag::Star), false)),
                Item::Term(term(Class::Tag(TokenTag::Slash), false)),
                Item::Term(term(Class::Tag(TokenTag::Percent), false)),
                Item::Term(term(Class::Tag(TokenTag::Amp), false)),
            ]),
            Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
            Item::Rule("conversion"),
        ]))),
    ])
}

fn r121_additive_tail() -> Item {
    Item::Seq(vec![
        Item::Rule("multiplicative_tail"),
        Item::Star(Box::new(Item::Seq(vec![
            Item::Alt(vec![
                Item::Term(term(Class::Tag(TokenTag::Plus), false)),
                Item::Term(term(Class::Tag(TokenTag::Minus), false)),
                Item::Term(term(Class::Tag(TokenTag::Pipe), false)),
            ]),
            Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
            Item::Rule("multiplicative"),
        ]))),
    ])
}

fn r122_stage_end() -> Item {
    Item::Peek(vec![vec![term(Class::Tag(TokenTag::Newline), false)], vec![term(Class::Tag(TokenTag::Semicolon), false)], vec![term(Class::Tag(TokenTag::RBrace), false)], vec![term(Class::Tag(TokenTag::PipeGt), false)], vec![term(Class::Tag(TokenTag::RParen), false)], vec![term(Class::Tag(TokenTag::RBracket), false)], vec![term(Class::Tag(TokenTag::Comma), false)]])
}

fn r123_condition_expression() -> Item {
    Item::Seq(vec![
        Item::Rule("condition_logical"),
        Item::Star(Box::new(Item::Seq(vec![
            Item::Term(term(Class::Tag(TokenTag::PipeGt), false)),
            Item::Rule("condition_pipe_stage"),
        ]))),
    ])
}

fn r124_condition_logical() -> Item {
    Item::Seq(vec![
        Item::Rule("condition_conjunction"),
        Item::Star(Box::new(Item::Seq(vec![
            Item::Alt(vec![
                Item::Alt(vec![
                    Item::Term(term(Class::Tag(TokenTag::QuestionQuestion), false)),
                ]),
                Item::Term(term(Class::Keyword(Keyword::Or), false)),
            ]),
            Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
            Item::Rule("condition_conjunction"),
        ]))),
    ])
}

fn r125_condition_conjunction() -> Item {
    Item::Seq(vec![
        Item::Rule("condition_equality"),
        Item::Star(Box::new(Item::Seq(vec![
            Item::Term(term(Class::Keyword(Keyword::And), false)),
            Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
            Item::Rule("condition_equality"),
        ]))),
    ])
}

fn r126_condition_equality() -> Item {
    Item::Alt(vec![
        Item::Rule("ordering"),
        Item::Seq(vec![
            Item::Rule("equality_operand"),
            Item::Star(Box::new(Item::Alt(vec![
                Item::Seq(vec![
                    Item::Alt(vec![
                        Item::Term(term(Class::Tag(TokenTag::EqEq), false)),
                        Item::Term(term(Class::Tag(TokenTag::BangEq), false)),
                    ]),
                    Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
                    Item::Rule("equality_operand"),
                ]),
                Item::Seq(vec![
                    Item::Term(term(Class::Word("is"), false)),
                    Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
                    Item::Rule("condition_test_pattern"),
                ]),
            ]))),
        ]),
    ])
}

fn r127_condition_pipe_stage() -> Item {
    Item::Alt(vec![
        Item::Rule("condition_stream_stage"),
        Item::Rule("condition_value_stage"),
    ])
}

fn r128_condition_value_stage() -> Item {
    Item::Seq(vec![
        Item::Not(vec![vec![term(Class::Word("where"), false)], vec![term(Class::Word("map"), false)], vec![term(Class::Word("par-map"), false)], vec![term(Class::Word("each"), false)], vec![term(Class::Word("batch"), false)], vec![term(Class::Word("sort"), false)], vec![term(Class::Word("sort-by"), false)], vec![term(Class::Word("take"), false)], vec![term(Class::Word("drop"), false)], vec![term(Class::Word("first"), false)], vec![term(Class::Word("last"), false)], vec![term(Class::Word("unique-by"), false)], vec![term(Class::Word("enumerate"), false)], vec![term(Class::Word("zip"), false)], vec![term(Class::Word("range"), false)], vec![term(Class::Word("repeat"), false)], vec![term(Class::Word("tee"), false)], vec![term(Class::Word("sum"), false)], vec![term(Class::Word("min"), false)], vec![term(Class::Word("max"), false)], vec![term(Class::Word("group-by"), false)], vec![term(Class::Word("fold"), false)], vec![term(Class::Word("reduce"), false)], vec![term(Class::Word("flat-map"), false)], vec![term(Class::Word("any"), false)], vec![term(Class::Word("all"), false)], vec![term(Class::Word("shuffle"), false)], vec![term(Class::Word("table"), false), term(Class::Tag(TokenTag::Dot), true), term(Class::Word("print"), true)], vec![term(Class::Word("text"), false), term(Class::Tag(TokenTag::Dot), true), term(Class::Word("lines"), true)], vec![term(Class::Word("bytes"), false), term(Class::Tag(TokenTag::Dot), true), term(Class::Word("chunks"), true)], vec![term(Class::Word("json"), false), term(Class::Tag(TokenTag::Dot), true), term(Class::Word("lines"), true)], vec![term(Class::Word("json"), false), term(Class::Tag(TokenTag::Dot), true), term(Class::Keyword(Keyword::Stream), true)], vec![term(Class::Word("count"), false)], vec![term(Class::Word("collect"), false)], vec![term(Class::Word("reduce-by"), false)]]),
        Item::Rule("condition_stage_expression"),
    ])
}

fn r129_condition_stage_expression() -> Item {
    Item::Rule("condition_logical")
}

fn r130_condition_stream_stage() -> Item {
    Item::Alt(vec![
        Item::Seq(vec![
            Item::Alt(vec![
                Item::Term(term(Class::Word("where"), false)),
                Item::Term(term(Class::Word("map"), false)),
                Item::Term(term(Class::Word("par-map"), false)),
                Item::Term(term(Class::Word("each"), false)),
                Item::Term(term(Class::Word("sort-by"), false)),
                Item::Term(term(Class::Word("unique-by"), false)),
                Item::Term(term(Class::Word("tee"), false)),
                Item::Term(term(Class::Word("group-by"), false)),
                Item::Term(term(Class::Word("flat-map"), false)),
                Item::Term(term(Class::Word("any"), false)),
                Item::Term(term(Class::Word("all"), false)),
            ]),
            Item::Alt(vec![
                Item::Seq(vec![
                    Item::Seq(vec![
                        Item::Term(term(Class::Tag(TokenTag::LParen), false)),
                        Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
                        Item::Term(term(Class::Tag(TokenTag::RParen), false)),
                    ]),
                    Item::Alt(vec![
                        Item::Seq(vec![
                            Item::Not(vec![vec![term(Class::Tag(TokenTag::LBrace), false)]]),
                            Item::Rule("condition_stage_expression"),
                        ]),
                        Item::Rule("stage_end"),
                        Item::Peek(vec![vec![term(Class::Tag(TokenTag::LBrace), false)]]),
                    ]),
                ]),
                Item::Seq(vec![
                    Item::Alt(vec![
                        Item::Seq(vec![
                            Item::Term(term(Class::Tag(TokenTag::LParen), false)),
                            Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
                            Item::Not(vec![vec![term(Class::Tag(TokenTag::RParen), false)], vec![term(Class::Tag(TokenTag::Newline), false)]]),
                            Item::Rule("call_arguments"),
                            Item::Term(term(Class::Tag(TokenTag::RParen), false)),
                        ]),
                        Item::Not(vec![vec![term(Class::Tag(TokenTag::LParen), false)]]),
                    ]),
                    Item::Alt(vec![
                        Item::Seq(vec![
                            Item::Rule("block"),
                            Item::Seq(vec![
                                Item::Star(Box::new(Item::Rule("postfix"))),
                                Item::Rule("condition_logical_tail"),
                            ]),
                        ]),
                        Item::Seq(vec![
                            Item::Not(vec![vec![term(Class::Tag(TokenTag::LBrace), false)]]),
                            Item::Rule("condition_stage_expression"),
                        ]),
                        Item::Rule("stage_end"),
                    ]),
                ]),
            ]),
        ]),
        Item::Seq(vec![
            Item::Alt(vec![
                Item::Term(term(Class::Word("batch"), false)),
                Item::Term(term(Class::Word("fold"), false)),
                Item::Term(term(Class::Word("reduce"), false)),
                Item::Term(term(Class::Word("count"), false)),
                Item::Term(term(Class::Word("collect"), false)),
                Item::Term(term(Class::Word("reduce-by"), false)),
            ]),
            Item::Alt(vec![
                Item::Seq(vec![
                    Item::Seq(vec![
                        Item::Term(term(Class::Tag(TokenTag::LParen), false)),
                        Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
                        Item::Term(term(Class::Tag(TokenTag::RParen), false)),
                    ]),
                    Item::Seq(vec![
                        Item::Star(Box::new(Item::Rule("postfix"))),
                        Item::Rule("condition_logical_tail"),
                    ]),
                ]),
                Item::Seq(vec![
                    Item::Alt(vec![
                        Item::Seq(vec![
                            Item::Term(term(Class::Tag(TokenTag::LParen), false)),
                            Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
                            Item::Not(vec![vec![term(Class::Tag(TokenTag::RParen), false)], vec![term(Class::Tag(TokenTag::Newline), false)]]),
                            Item::Rule("call_arguments"),
                            Item::Term(term(Class::Tag(TokenTag::RParen), false)),
                        ]),
                        Item::Not(vec![vec![term(Class::Tag(TokenTag::LParen), false)]]),
                    ]),
                    Item::Alt(vec![
                        Item::Seq(vec![
                            Item::Rule("block"),
                            Item::Seq(vec![
                                Item::Star(Box::new(Item::Rule("postfix"))),
                                Item::Rule("condition_logical_tail"),
                            ]),
                        ]),
                        Item::Seq(vec![
                            Item::Not(vec![vec![term(Class::Tag(TokenTag::LBrace), false)]]),
                            Item::Seq(vec![
                                Item::Star(Box::new(Item::Rule("postfix"))),
                                Item::Rule("condition_logical_tail"),
                            ]),
                        ]),
                    ]),
                ]),
            ]),
        ]),
        Item::Seq(vec![
            Item::Alt(vec![
                Item::Term(term(Class::Word("sort"), false)),
                Item::Term(term(Class::Word("take"), false)),
                Item::Term(term(Class::Word("drop"), false)),
                Item::Term(term(Class::Word("first"), false)),
                Item::Term(term(Class::Word("last"), false)),
                Item::Term(term(Class::Word("enumerate"), false)),
                Item::Term(term(Class::Word("zip"), false)),
                Item::Term(term(Class::Word("range"), false)),
                Item::Term(term(Class::Word("repeat"), false)),
                Item::Term(term(Class::Word("sum"), false)),
                Item::Term(term(Class::Word("min"), false)),
                Item::Term(term(Class::Word("max"), false)),
                Item::Term(term(Class::Word("shuffle"), false)),
                Item::Seq(vec![
                    Item::Term(term(Class::Word("table"), false)),
                    Item::Term(term(Class::Tag(TokenTag::Dot), true)),
                    Item::Term(term(Class::Word("print"), true)),
                ]),
                Item::Seq(vec![
                    Item::Term(term(Class::Word("text"), false)),
                    Item::Term(term(Class::Tag(TokenTag::Dot), true)),
                    Item::Term(term(Class::Word("lines"), true)),
                ]),
                Item::Seq(vec![
                    Item::Term(term(Class::Word("bytes"), false)),
                    Item::Term(term(Class::Tag(TokenTag::Dot), true)),
                    Item::Term(term(Class::Word("chunks"), true)),
                ]),
                Item::Seq(vec![
                    Item::Term(term(Class::Word("json"), false)),
                    Item::Term(term(Class::Tag(TokenTag::Dot), true)),
                    Item::Term(term(Class::Word("lines"), true)),
                ]),
                Item::Seq(vec![
                    Item::Term(term(Class::Word("json"), false)),
                    Item::Term(term(Class::Tag(TokenTag::Dot), true)),
                    Item::Term(term(Class::Keyword(Keyword::Stream), true)),
                ]),
            ]),
            Item::Alt(vec![
                Item::Seq(vec![
                    Item::Term(term(Class::Tag(TokenTag::LParen), false)),
                    Item::Rule("call_arguments"),
                    Item::Term(term(Class::Tag(TokenTag::RParen), false)),
                ]),
                Item::Not(vec![vec![term(Class::Tag(TokenTag::LParen), false)]]),
            ]),
            Item::Seq(vec![
                Item::Star(Box::new(Item::Rule("postfix"))),
                Item::Rule("condition_logical_tail"),
            ]),
        ]),
    ])
}

fn r131_condition_equality_tail() -> Item {
    Item::Alt(vec![
        Item::Seq(vec![
            Item::Rule("additive_tail"),
            Item::Alt(vec![
                Item::Term(term(Class::Tag(TokenTag::Lt), false)),
                Item::Term(term(Class::Tag(TokenTag::Le), false)),
                Item::Term(term(Class::Tag(TokenTag::Gt), false)),
                Item::Term(term(Class::Tag(TokenTag::Ge), false)),
            ]),
            Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
            Item::Rule("additive"),
        ]),
        Item::Seq(vec![
            Item::Rule("additive_tail"),
            Item::Star(Box::new(Item::Seq(vec![
                Item::Alt(vec![
                    Item::Term(term(Class::Keyword(Keyword::In), false)),
                    Item::Seq(vec![
                        Item::Term(term(Class::Keyword(Keyword::Not), false)),
                        Item::Term(term(Class::Keyword(Keyword::In), false)),
                    ]),
                ]),
                Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
                Item::Rule("additive"),
            ]))),
            Item::Star(Box::new(Item::Alt(vec![
                Item::Seq(vec![
                    Item::Alt(vec![
                        Item::Term(term(Class::Tag(TokenTag::EqEq), false)),
                        Item::Term(term(Class::Tag(TokenTag::BangEq), false)),
                    ]),
                    Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
                    Item::Rule("equality_operand"),
                ]),
                Item::Seq(vec![
                    Item::Term(term(Class::Word("is"), false)),
                    Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
                    Item::Rule("condition_test_pattern"),
                ]),
            ]))),
        ]),
    ])
}

fn r132_condition_conjunction_tail() -> Item {
    Item::Seq(vec![
        Item::Rule("condition_equality_tail"),
        Item::Star(Box::new(Item::Seq(vec![
            Item::Term(term(Class::Keyword(Keyword::And), false)),
            Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
            Item::Rule("condition_equality"),
        ]))),
    ])
}

fn r133_condition_logical_tail() -> Item {
    Item::Seq(vec![
        Item::Rule("condition_conjunction_tail"),
        Item::Star(Box::new(Item::Seq(vec![
            Item::Alt(vec![
                Item::Alt(vec![
                    Item::Term(term(Class::Tag(TokenTag::QuestionQuestion), false)),
                ]),
                Item::Term(term(Class::Keyword(Keyword::Or), false)),
            ]),
            Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
            Item::Rule("condition_conjunction"),
        ]))),
    ])
}

fn r134_test_pattern() -> Item {
    Item::Alt(vec![
        Item::Seq(vec![
            Item::Rule("builtin_type"),
            Item::Opt(Box::new(Item::Rule("type_arguments"))),
            Item::Opt(Box::new(Item::Term(term(Class::Tag(TokenTag::Question), false)))),
        ]),
        Item::Seq(vec![
            Item::Rule("angle_builtin_type"),
            Item::Opt(Box::new(Item::Term(term(Class::Tag(TokenTag::Question), false)))),
        ]),
        Item::Seq(vec![
            Item::Rule("named_type"),
            Item::Alt(vec![
                Item::Seq(vec![
                    Item::Rule("type_arguments"),
                    Item::Opt(Box::new(Item::Term(term(Class::Tag(TokenTag::Question), false)))),
                ]),
                Item::Term(term(Class::Tag(TokenTag::Question), false)),
            ]),
        ]),
        Item::Seq(vec![
            Item::Alt(vec![
                Item::Seq(vec![
                    Item::Alt(vec![
                        Item::Term(term(Class::Word("_"), false)),
                        Item::Seq(vec![
                            Item::Not(vec![vec![term(Class::Word("is"), false)]]),
                            Item::Term(term(Class::Name, false)),
                        ]),
                    ]),
                    Item::Term(term(Class::Word("is"), false)),
                    Item::Rule("type_expr"),
                ]),
                Item::Rule("primary_pattern"),
            ]),
            Item::Star(Box::new(Item::Seq(vec![
                Item::Term(term(Class::Word("as"), false)),
                Item::Not(vec![vec![term(Class::Word("_"), false)]]),
                Item::Term(term(Class::Tag(TokenTag::Ident), false)),
            ]))),
        ]),
    ])
}

fn r135_pattern() -> Item {
    Item::Seq(vec![
        Item::Rule("alias_pattern"),
        Item::Star(Box::new(Item::Seq(vec![
            Item::Term(term(Class::Tag(TokenTag::Pipe), false)),
            Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
            Item::Rule("alias_pattern"),
        ]))),
    ])
}

fn r136_alias_pattern() -> Item {
    Item::Seq(vec![
        Item::Rule("typed_pattern"),
        Item::Star(Box::new(Item::Seq(vec![
            Item::Term(term(Class::Word("as"), false)),
            Item::Not(vec![vec![term(Class::Word("_"), false)]]),
            Item::Term(term(Class::Tag(TokenTag::Ident), false)),
        ]))),
    ])
}

fn r137_typed_pattern() -> Item {
    Item::Alt(vec![
        Item::Seq(vec![
            Item::Alt(vec![
                Item::Term(term(Class::Word("_"), false)),
                Item::Seq(vec![
                    Item::Not(vec![vec![term(Class::Word("is"), false)]]),
                    Item::Term(term(Class::Name, false)),
                ]),
            ]),
            Item::Term(term(Class::Word("is"), false)),
            Item::Rule("type_expr"),
        ]),
        Item::Rule("primary_pattern"),
    ])
}

fn r138_primary_pattern() -> Item {
    Item::Alt(vec![
        Item::Seq(vec![
            Item::Term(term(Class::Tag(TokenTag::LParen), false)),
            Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
            Item::Rule("pattern"),
            Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
            Item::Term(term(Class::Tag(TokenTag::RParen), false)),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Word("_"), false)),
            Item::Not(vec![vec![term(Class::Word("is"), false)]]),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Word("is"), false)),
            Item::Term(term(Class::Tag(TokenTag::Ident), false)),
            Item::Opt(Box::new(Item::Seq(vec![
                Item::Term(term(Class::Tag(TokenTag::Dot), false)),
                Item::Term(term(Class::Tag(TokenTag::Ident), false)),
            ]))),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Name, false)),
            Item::Seq(vec![
                Item::Term(term(Class::Tag(TokenTag::Dot), false)),
                Item::Term(term(Class::Tag(TokenTag::Ident), false)),
            ]),
            Item::Term(term(Class::Tag(TokenTag::LParen), false)),
            Item::Opt(Box::new(Item::Rule("pattern"))),
            Item::Term(term(Class::Tag(TokenTag::RParen), false)),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Name, false)),
            Item::Seq(vec![
                Item::Term(term(Class::Tag(TokenTag::Dot), false)),
                Item::Term(term(Class::Tag(TokenTag::Ident), false)),
            ]),
            Item::Opt(Box::new(Item::Seq(vec![
                Item::Term(term(Class::Tag(TokenTag::Dot), false)),
                Item::Term(term(Class::Tag(TokenTag::Ident), false)),
            ]))),
            Item::Opt(Box::new(Item::Rule("record_pattern"))),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Name, false)),
            Item::Term(term(Class::Tag(TokenTag::LParen), false)),
            Item::Opt(Box::new(Item::Seq(vec![
                Item::Rule("pattern"),
                Item::Star(Box::new(Item::Seq(vec![
                    Item::Term(term(Class::Tag(TokenTag::Comma), false)),
                    Item::Rule("pattern"),
                ]))),
                Item::Opt(Box::new(Item::Term(term(Class::Tag(TokenTag::Comma), false)))),
            ]))),
            Item::Term(term(Class::Tag(TokenTag::RParen), false)),
        ]),
        Item::Seq(vec![
            Item::Seq(vec![
                Item::Term(term(Class::Tag(TokenTag::Dot), false)),
                Item::Term(term(Class::Tag(TokenTag::Ident), false)),
            ]),
            Item::Term(term(Class::Tag(TokenTag::LParen), false)),
            Item::Opt(Box::new(Item::Seq(vec![
                Item::Rule("pattern"),
                Item::Star(Box::new(Item::Seq(vec![
                    Item::Term(term(Class::Tag(TokenTag::Comma), false)),
                    Item::Rule("pattern"),
                ]))),
                Item::Opt(Box::new(Item::Term(term(Class::Tag(TokenTag::Comma), false)))),
            ]))),
            Item::Term(term(Class::Tag(TokenTag::RParen), false)),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Tag(TokenTag::Dot), false)),
            Item::Term(term(Class::Tag(TokenTag::Ident), false)),
            Item::Opt(Box::new(Item::Rule("record_pattern"))),
        ]),
        Item::Seq(vec![
            Item::Not(vec![vec![term(Class::Word("is"), false)], vec![term(Class::Word("_"), false)]]),
            Item::Term(term(Class::Name, false)),
            Item::Not(vec![vec![term(Class::Word("is"), false)]]),
        ]),
        Item::Seq(vec![
            Item::Rule("contextual_name"),
            Item::Not(vec![vec![term(Class::Word("is"), false)]]),
        ]),
        Item::Term(term(Class::Keyword(Keyword::Null), false)),
        Item::Term(term(Class::Keyword(Keyword::True), false)),
        Item::Term(term(Class::Keyword(Keyword::False), false)),
        Item::Seq(vec![
            Item::Term(term(Class::Tag(TokenTag::Minus), false)),
            Item::Alt(vec![
                Item::Term(term(Class::Tag(TokenTag::Int), true)),
                Item::Term(term(Class::Tag(TokenTag::Float), true)),
            ]),
        ]),
        Item::Term(term(Class::Tag(TokenTag::Int), false)),
        Item::Term(term(Class::Tag(TokenTag::Float), false)),
        Item::Term(term(Class::Tag(TokenTag::Duration), false)),
        Item::Term(term(Class::Tag(TokenTag::String), false)),
        Item::Term(term(Class::Tag(TokenTag::Bytes), false)),
        Item::Term(term(Class::Tag(TokenTag::FmtString), false)),
        Item::Rule("list_pattern"),
        Item::Rule("record_pattern"),
    ])
}

fn r139_list_pattern() -> Item {
    Item::Seq(vec![
        Item::Term(term(Class::Tag(TokenTag::LBracket), false)),
        Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
        Item::Opt(Box::new(Item::Seq(vec![
            Item::Alt(vec![
                Item::Seq(vec![
                    Item::Rule("pattern"),
                    Item::Star(Box::new(Item::Seq(vec![
                        Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
                        Item::Term(term(Class::Tag(TokenTag::Comma), false)),
                        Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
                        Item::Rule("pattern"),
                    ]))),
                    Item::Opt(Box::new(Item::Seq(vec![
                        Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
                        Item::Term(term(Class::Tag(TokenTag::Comma), false)),
                        Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
                        Item::Rule("list_rest"),
                    ]))),
                ]),
                Item::Rule("list_rest"),
            ]),
            Item::Opt(Box::new(Item::Seq(vec![
                Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
                Item::Term(term(Class::Tag(TokenTag::Comma), false)),
            ]))),
        ]))),
        Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
        Item::Term(term(Class::Tag(TokenTag::RBracket), false)),
    ])
}

fn r140_list_rest() -> Item {
    Item::Seq(vec![
        Item::Seq(vec![
            Item::Term(term(Class::Tag(TokenTag::Dot), false)),
            Item::Term(term(Class::Tag(TokenTag::Dot), true)),
        ]),
        Item::Opt(Box::new(Item::Term(term(Class::Tag(TokenTag::Ident), false)))),
    ])
}

fn r141_record_pattern() -> Item {
    Item::Seq(vec![
        Item::Term(term(Class::Tag(TokenTag::LBrace), false)),
        Item::List { item: Box::new(Item::Rule("record_pattern_field")), lines: true, min_one: false },
        Item::Term(term(Class::Tag(TokenTag::RBrace), false)),
    ])
}

fn r142_record_pattern_field() -> Item {
    Item::Alt(vec![
        Item::Seq(vec![
            Item::Term(term(Class::Tag(TokenTag::Dot), false)),
            Item::Term(term(Class::Tag(TokenTag::Dot), true)),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Label, false)),
            Item::Term(term(Class::Tag(TokenTag::Colon), false)),
            Item::Rule("pattern"),
        ]),
        Item::Term(term(Class::Tag(TokenTag::Ident), false)),
    ])
}

fn r143_condition_primary_pattern() -> Item {
    Item::Alt(vec![
        Item::Seq(vec![
            Item::Term(term(Class::Tag(TokenTag::LParen), false)),
            Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
            Item::Rule("pattern"),
            Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
            Item::Term(term(Class::Tag(TokenTag::RParen), false)),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Word("_"), false)),
            Item::Not(vec![vec![term(Class::Word("is"), false)]]),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Word("is"), false)),
            Item::Term(term(Class::Tag(TokenTag::Ident), false)),
            Item::Opt(Box::new(Item::Seq(vec![
                Item::Term(term(Class::Tag(TokenTag::Dot), false)),
                Item::Term(term(Class::Tag(TokenTag::Ident), false)),
            ]))),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Name, false)),
            Item::Seq(vec![
                Item::Term(term(Class::Tag(TokenTag::Dot), false)),
                Item::Term(term(Class::Tag(TokenTag::Ident), false)),
            ]),
            Item::Term(term(Class::Tag(TokenTag::LParen), false)),
            Item::Opt(Box::new(Item::Rule("pattern"))),
            Item::Term(term(Class::Tag(TokenTag::RParen), false)),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Name, false)),
            Item::Seq(vec![
                Item::Term(term(Class::Tag(TokenTag::Dot), false)),
                Item::Term(term(Class::Tag(TokenTag::Ident), false)),
            ]),
            Item::Opt(Box::new(Item::Seq(vec![
                Item::Term(term(Class::Tag(TokenTag::Dot), false)),
                Item::Term(term(Class::Tag(TokenTag::Ident), false)),
            ]))),
            Item::Opt(Box::new(Item::Rule("condition_payload"))),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Name, false)),
            Item::Term(term(Class::Tag(TokenTag::LParen), false)),
            Item::Opt(Box::new(Item::Seq(vec![
                Item::Rule("pattern"),
                Item::Star(Box::new(Item::Seq(vec![
                    Item::Term(term(Class::Tag(TokenTag::Comma), false)),
                    Item::Rule("pattern"),
                ]))),
                Item::Opt(Box::new(Item::Term(term(Class::Tag(TokenTag::Comma), false)))),
            ]))),
            Item::Term(term(Class::Tag(TokenTag::RParen), false)),
        ]),
        Item::Seq(vec![
            Item::Seq(vec![
                Item::Term(term(Class::Tag(TokenTag::Dot), false)),
                Item::Term(term(Class::Tag(TokenTag::Ident), false)),
            ]),
            Item::Term(term(Class::Tag(TokenTag::LParen), false)),
            Item::Opt(Box::new(Item::Seq(vec![
                Item::Rule("pattern"),
                Item::Star(Box::new(Item::Seq(vec![
                    Item::Term(term(Class::Tag(TokenTag::Comma), false)),
                    Item::Rule("pattern"),
                ]))),
                Item::Opt(Box::new(Item::Term(term(Class::Tag(TokenTag::Comma), false)))),
            ]))),
            Item::Term(term(Class::Tag(TokenTag::RParen), false)),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Tag(TokenTag::Dot), false)),
            Item::Term(term(Class::Tag(TokenTag::Ident), false)),
            Item::Opt(Box::new(Item::Rule("condition_payload"))),
        ]),
        Item::Seq(vec![
            Item::Not(vec![vec![term(Class::Word("is"), false)], vec![term(Class::Word("_"), false)]]),
            Item::Term(term(Class::Name, false)),
            Item::Not(vec![vec![term(Class::Word("is"), false)]]),
        ]),
        Item::Term(term(Class::Keyword(Keyword::Null), false)),
        Item::Term(term(Class::Keyword(Keyword::True), false)),
        Item::Term(term(Class::Keyword(Keyword::False), false)),
        Item::Seq(vec![
            Item::Term(term(Class::Tag(TokenTag::Minus), false)),
            Item::Alt(vec![
                Item::Term(term(Class::Tag(TokenTag::Int), true)),
                Item::Term(term(Class::Tag(TokenTag::Float), true)),
            ]),
        ]),
        Item::Term(term(Class::Tag(TokenTag::Int), false)),
        Item::Term(term(Class::Tag(TokenTag::Float), false)),
        Item::Term(term(Class::Tag(TokenTag::Duration), false)),
        Item::Term(term(Class::Tag(TokenTag::String), false)),
        Item::Term(term(Class::Tag(TokenTag::Bytes), false)),
        Item::Term(term(Class::Tag(TokenTag::FmtString), false)),
        Item::Rule("list_pattern"),
        Item::Rule("record_pattern"),
    ])
}

fn r144_condition_payload() -> Item {
    Item::Seq(vec![
        Item::Term(term(Class::Tag(TokenTag::LBrace), false)),
        Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
        Item::Alt(vec![
            Item::Seq(vec![
                Item::Term(term(Class::Tag(TokenTag::Dot), false)),
                Item::Term(term(Class::Tag(TokenTag::Dot), true)),
            ]),
            Item::Seq(vec![
                Item::Term(term(Class::Tag(TokenTag::Ident), false)),
                Item::Term(term(Class::Tag(TokenTag::Colon), false)),
                Item::Rule("pattern"),
            ]),
        ]),
        Item::Star(Box::new(Item::Seq(vec![
            Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
            Item::Term(term(Class::Tag(TokenTag::Comma), false)),
            Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
            Item::Rule("record_pattern_field"),
        ]))),
        Item::Opt(Box::new(Item::Seq(vec![
            Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
            Item::Term(term(Class::Tag(TokenTag::Comma), false)),
        ]))),
        Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
        Item::Term(term(Class::Tag(TokenTag::RBrace), false)),
    ])
}

fn r145_condition_test_pattern() -> Item {
    Item::Alt(vec![
        Item::Seq(vec![
            Item::Rule("builtin_type"),
            Item::Opt(Box::new(Item::Rule("type_arguments"))),
            Item::Opt(Box::new(Item::Term(term(Class::Tag(TokenTag::Question), false)))),
        ]),
        Item::Seq(vec![
            Item::Rule("angle_builtin_type"),
            Item::Opt(Box::new(Item::Term(term(Class::Tag(TokenTag::Question), false)))),
        ]),
        Item::Seq(vec![
            Item::Rule("named_type"),
            Item::Alt(vec![
                Item::Seq(vec![
                    Item::Rule("type_arguments"),
                    Item::Opt(Box::new(Item::Term(term(Class::Tag(TokenTag::Question), false)))),
                ]),
                Item::Term(term(Class::Tag(TokenTag::Question), false)),
            ]),
        ]),
        Item::Seq(vec![
            Item::Alt(vec![
                Item::Seq(vec![
                    Item::Alt(vec![
                        Item::Term(term(Class::Word("_"), false)),
                        Item::Seq(vec![
                            Item::Not(vec![vec![term(Class::Word("is"), false)]]),
                            Item::Term(term(Class::Name, false)),
                        ]),
                    ]),
                    Item::Term(term(Class::Word("is"), false)),
                    Item::Rule("type_expr"),
                ]),
                Item::Rule("condition_primary_pattern"),
            ]),
            Item::Star(Box::new(Item::Seq(vec![
                Item::Term(term(Class::Word("as"), false)),
                Item::Not(vec![vec![term(Class::Word("_"), false)]]),
                Item::Term(term(Class::Tag(TokenTag::Ident), false)),
            ]))),
        ]),
    ])
}

fn r146_type_expr() -> Item {
    Item::Alt(vec![
        Item::Rule("callable_type"),
        Item::Seq(vec![
            Item::Alt(vec![
                Item::Rule("builtin_type"),
                Item::Rule("named_type"),
            ]),
            Item::Opt(Box::new(Item::Rule("type_arguments"))),
            Item::Opt(Box::new(Item::Term(term(Class::Tag(TokenTag::Question), false)))),
        ]),
        Item::Seq(vec![
            Item::Alt(vec![
                Item::Rule("angle_builtin_type"),
                Item::Seq(vec![
                    Item::Rule("named_type"),
                    Item::Rule("angle_arguments"),
                ]),
            ]),
            Item::Opt(Box::new(Item::Term(term(Class::Tag(TokenTag::Question), false)))),
        ]),
    ])
}

fn r147_callable_type() -> Item {
    Item::Alt(vec![
        Item::Seq(vec![
            Item::Term(term(Class::Keyword(Keyword::Proc), false)),
            Item::Seq(vec![
                Item::Term(term(Class::Tag(TokenTag::LParen), false)),
                Item::Rule("parameters"),
                Item::Term(term(Class::Tag(TokenTag::RParen), false)),
            ]),
            Item::Opt(Box::new(Item::Rule("effects"))),
            Item::Seq(vec![
                Item::Term(term(Class::Tag(TokenTag::Arrow), false)),
                Item::Rule("type_expr"),
            ]),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Keyword(Keyword::Pure), false)),
            Item::Seq(vec![
                Item::Term(term(Class::Tag(TokenTag::LParen), false)),
                Item::Rule("parameters"),
                Item::Term(term(Class::Tag(TokenTag::RParen), false)),
            ]),
            Item::Seq(vec![
                Item::Term(term(Class::Tag(TokenTag::Arrow), false)),
                Item::Rule("type_expr"),
            ]),
        ]),
    ])
}

fn r148_builtin_type() -> Item {
    Item::Alt(vec![
        Item::Seq(vec![
            Item::Term(term(Class::Word("List"), false)),
            Item::Term(term(Class::Tag(TokenTag::LBracket), false)),
            Item::Rule("type_expr"),
            Item::Term(term(Class::Tag(TokenTag::RBracket), false)),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Word("Map"), false)),
            Item::Term(term(Class::Tag(TokenTag::LBracket), false)),
            Item::Rule("type_expr"),
            Item::Opt(Box::new(Item::Seq(vec![
                Item::Term(term(Class::Tag(TokenTag::Comma), false)),
                Item::Rule("type_expr"),
            ]))),
            Item::Term(term(Class::Tag(TokenTag::RBracket), false)),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Word("Stream"), false)),
            Item::Term(term(Class::Tag(TokenTag::LBracket), false)),
            Item::Rule("type_expr"),
            Item::Term(term(Class::Tag(TokenTag::RBracket), false)),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Word("Module"), false)),
            Item::Term(term(Class::Tag(TokenTag::LBracket), false)),
            Item::Rule("type_expr"),
            Item::Term(term(Class::Tag(TokenTag::RBracket), false)),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Word("Result"), false)),
            Item::Term(term(Class::Tag(TokenTag::LBracket), false)),
            Item::Rule("type_expr"),
            Item::Opt(Box::new(Item::Seq(vec![
                Item::Term(term(Class::Tag(TokenTag::Comma), false)),
                Item::Rule("type_expr"),
            ]))),
            Item::Term(term(Class::Tag(TokenTag::RBracket), false)),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Word("Union"), false)),
            Item::Term(term(Class::Tag(TokenTag::LBracket), false)),
            Item::Rule("type_expr"),
            Item::Star(Box::new(Item::Seq(vec![
                Item::Term(term(Class::Tag(TokenTag::Comma), false)),
                Item::Rule("type_expr"),
            ]))),
            Item::Term(term(Class::Tag(TokenTag::RBracket), false)),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Word("NonEmpty"), false)),
            Item::Term(term(Class::Tag(TokenTag::LBracket), false)),
            Item::Rule("type_expr"),
            Item::Term(term(Class::Tag(TokenTag::RBracket), false)),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Word("Set"), false)),
            Item::Term(term(Class::Tag(TokenTag::LBracket), false)),
            Item::Rule("type_expr"),
            Item::Term(term(Class::Tag(TokenTag::RBracket), false)),
        ]),
    ])
}

fn r149_named_type() -> Item {
    Item::Seq(vec![
        Item::Not(vec![vec![term(Class::Word("List"), false)], vec![term(Class::Word("Map"), false)], vec![term(Class::Word("Stream"), false)], vec![term(Class::Word("Module"), false)], vec![term(Class::Word("Result"), false)], vec![term(Class::Word("Union"), false)], vec![term(Class::Word("NonEmpty"), false)], vec![term(Class::Word("Set"), false)]]),
        Item::Term(term(Class::Tag(TokenTag::Ident), false)),
        Item::Opt(Box::new(Item::Seq(vec![
            Item::Term(term(Class::Tag(TokenTag::Dot), false)),
            Item::Term(term(Class::Tag(TokenTag::Ident), false)),
        ]))),
    ])
}

fn r150_optional_type() -> Item {
    Item::Seq(vec![
        Item::Alt(vec![
            Item::Seq(vec![
                Item::Alt(vec![
                    Item::Rule("declared_builtin_type"),
                    Item::Rule("named_type"),
                ]),
                Item::Opt(Box::new(Item::Rule("declared_type_arguments"))),
            ]),
            Item::Rule("declared_angle_builtin_type"),
            Item::Seq(vec![
                Item::Rule("named_type"),
                Item::Rule("declared_angle_arguments"),
            ]),
        ]),
        Item::Term(term(Class::Tag(TokenTag::Question), false)),
    ])
}

fn r151_type_arguments() -> Item {
    Item::Seq(vec![
        Item::Term(term(Class::Tag(TokenTag::LBracket), false)),
        Item::Opt(Box::new(Item::Seq(vec![
            Item::Rule("type_expr"),
            Item::Star(Box::new(Item::Seq(vec![
                Item::Term(term(Class::Tag(TokenTag::Comma), false)),
                Item::Rule("type_expr"),
            ]))),
        ]))),
        Item::Term(term(Class::Tag(TokenTag::RBracket), false)),
    ])
}

fn r152_angle_builtin_type() -> Item {
    Item::Alt(vec![
        Item::Seq(vec![
            Item::Term(term(Class::Word("List"), false)),
            Item::Term(term(Class::Tag(TokenTag::Lt), false)),
            Item::Rule("type_expr"),
            Item::Term(term(Class::Tag(TokenTag::Gt), false)),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Word("List"), false)),
            Item::Term(term(Class::Tag(TokenTag::Lt), false)),
            Item::Rule("angle_close_two"),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Word("Map"), false)),
            Item::Term(term(Class::Tag(TokenTag::Lt), false)),
            Item::Rule("type_expr"),
            Item::Opt(Box::new(Item::Seq(vec![
                Item::Term(term(Class::Tag(TokenTag::Comma), false)),
                Item::Rule("type_expr"),
            ]))),
            Item::Term(term(Class::Tag(TokenTag::Gt), false)),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Word("Map"), false)),
            Item::Term(term(Class::Tag(TokenTag::Lt), false)),
            Item::Rule("angle_close_two"),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Word("Map"), false)),
            Item::Term(term(Class::Tag(TokenTag::Lt), false)),
            Item::Rule("type_expr"),
            Item::Term(term(Class::Tag(TokenTag::Comma), false)),
            Item::Rule("angle_close_two"),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Word("Stream"), false)),
            Item::Term(term(Class::Tag(TokenTag::Lt), false)),
            Item::Rule("type_expr"),
            Item::Term(term(Class::Tag(TokenTag::Gt), false)),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Word("Stream"), false)),
            Item::Term(term(Class::Tag(TokenTag::Lt), false)),
            Item::Rule("angle_close_two"),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Word("Module"), false)),
            Item::Term(term(Class::Tag(TokenTag::Lt), false)),
            Item::Rule("type_expr"),
            Item::Term(term(Class::Tag(TokenTag::Gt), false)),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Word("Module"), false)),
            Item::Term(term(Class::Tag(TokenTag::Lt), false)),
            Item::Rule("angle_close_two"),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Word("Result"), false)),
            Item::Term(term(Class::Tag(TokenTag::Lt), false)),
            Item::Rule("type_expr"),
            Item::Opt(Box::new(Item::Seq(vec![
                Item::Term(term(Class::Tag(TokenTag::Comma), false)),
                Item::Rule("type_expr"),
            ]))),
            Item::Term(term(Class::Tag(TokenTag::Gt), false)),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Word("Result"), false)),
            Item::Term(term(Class::Tag(TokenTag::Lt), false)),
            Item::Rule("angle_close_two"),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Word("Result"), false)),
            Item::Term(term(Class::Tag(TokenTag::Lt), false)),
            Item::Rule("type_expr"),
            Item::Term(term(Class::Tag(TokenTag::Comma), false)),
            Item::Rule("angle_close_two"),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Word("Union"), false)),
            Item::Term(term(Class::Tag(TokenTag::Lt), false)),
            Item::Rule("type_expr"),
            Item::Star(Box::new(Item::Seq(vec![
                Item::Term(term(Class::Tag(TokenTag::Comma), false)),
                Item::Rule("type_expr"),
            ]))),
            Item::Term(term(Class::Tag(TokenTag::Gt), false)),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Word("Union"), false)),
            Item::Term(term(Class::Tag(TokenTag::Lt), false)),
            Item::Star(Box::new(Item::Seq(vec![
                Item::Rule("type_expr"),
                Item::Term(term(Class::Tag(TokenTag::Comma), false)),
            ]))),
            Item::Rule("angle_close_two"),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Word("NonEmpty"), false)),
            Item::Term(term(Class::Tag(TokenTag::Lt), false)),
            Item::Rule("type_expr"),
            Item::Term(term(Class::Tag(TokenTag::Gt), false)),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Word("NonEmpty"), false)),
            Item::Term(term(Class::Tag(TokenTag::Lt), false)),
            Item::Rule("angle_close_two"),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Word("Set"), false)),
            Item::Term(term(Class::Tag(TokenTag::Lt), false)),
            Item::Rule("type_expr"),
            Item::Term(term(Class::Tag(TokenTag::Gt), false)),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Word("Set"), false)),
            Item::Term(term(Class::Tag(TokenTag::Lt), false)),
            Item::Rule("angle_close_two"),
        ]),
    ])
}

fn r153_angle_arguments() -> Item {
    Item::Alt(vec![
        Item::Seq(vec![
            Item::Term(term(Class::Tag(TokenTag::Lt), false)),
            Item::Rule("type_expr"),
            Item::Star(Box::new(Item::Seq(vec![
                Item::Term(term(Class::Tag(TokenTag::Comma), false)),
                Item::Rule("type_expr"),
            ]))),
            Item::Term(term(Class::Tag(TokenTag::Gt), false)),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Tag(TokenTag::Lt), false)),
            Item::Star(Box::new(Item::Seq(vec![
                Item::Rule("type_expr"),
                Item::Term(term(Class::Tag(TokenTag::Comma), false)),
            ]))),
            Item::Rule("angle_close_two"),
        ]),
    ])
}

fn r154_angle_close_two() -> Item {
    Item::Alt(vec![
        Item::Seq(vec![
            Item::Term(term(Class::Word("List"), false)),
            Item::Term(term(Class::Tag(TokenTag::Lt), false)),
            Item::Rule("type_expr"),
            Item::Term(term(Class::Tag(TokenTag::GtGt), false)),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Word("Map"), false)),
            Item::Term(term(Class::Tag(TokenTag::Lt), false)),
            Item::Rule("type_expr"),
            Item::Opt(Box::new(Item::Seq(vec![
                Item::Term(term(Class::Tag(TokenTag::Comma), false)),
                Item::Rule("type_expr"),
            ]))),
            Item::Term(term(Class::Tag(TokenTag::GtGt), false)),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Word("Stream"), false)),
            Item::Term(term(Class::Tag(TokenTag::Lt), false)),
            Item::Rule("type_expr"),
            Item::Term(term(Class::Tag(TokenTag::GtGt), false)),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Word("Module"), false)),
            Item::Term(term(Class::Tag(TokenTag::Lt), false)),
            Item::Rule("type_expr"),
            Item::Term(term(Class::Tag(TokenTag::GtGt), false)),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Word("Result"), false)),
            Item::Term(term(Class::Tag(TokenTag::Lt), false)),
            Item::Rule("type_expr"),
            Item::Opt(Box::new(Item::Seq(vec![
                Item::Term(term(Class::Tag(TokenTag::Comma), false)),
                Item::Rule("type_expr"),
            ]))),
            Item::Term(term(Class::Tag(TokenTag::GtGt), false)),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Word("Union"), false)),
            Item::Term(term(Class::Tag(TokenTag::Lt), false)),
            Item::Rule("type_expr"),
            Item::Star(Box::new(Item::Seq(vec![
                Item::Term(term(Class::Tag(TokenTag::Comma), false)),
                Item::Rule("type_expr"),
            ]))),
            Item::Term(term(Class::Tag(TokenTag::GtGt), false)),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Word("NonEmpty"), false)),
            Item::Term(term(Class::Tag(TokenTag::Lt), false)),
            Item::Rule("type_expr"),
            Item::Term(term(Class::Tag(TokenTag::GtGt), false)),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Word("Set"), false)),
            Item::Term(term(Class::Tag(TokenTag::Lt), false)),
            Item::Rule("type_expr"),
            Item::Term(term(Class::Tag(TokenTag::GtGt), false)),
        ]),
        Item::Seq(vec![
            Item::Rule("named_type"),
            Item::Term(term(Class::Tag(TokenTag::Lt), false)),
            Item::Rule("type_expr"),
            Item::Star(Box::new(Item::Seq(vec![
                Item::Term(term(Class::Tag(TokenTag::Comma), false)),
                Item::Rule("type_expr"),
            ]))),
            Item::Term(term(Class::Tag(TokenTag::GtGt), false)),
        ]),
    ])
}

fn r155_square_close() -> Item {
    Item::Alt(vec![
        Item::Term(term(Class::Tag(TokenTag::RBracket), false)),
        Item::Term(term(Class::Tag(TokenTag::Gt), false)),
    ])
}

fn r156_declared_type_expr() -> Item {
    Item::Alt(vec![
        Item::Rule("callable_type"),
        Item::Seq(vec![
            Item::Alt(vec![
                Item::Rule("declared_builtin_type"),
                Item::Rule("named_type"),
            ]),
            Item::Opt(Box::new(Item::Rule("declared_type_arguments"))),
            Item::Opt(Box::new(Item::Term(term(Class::Tag(TokenTag::Question), false)))),
        ]),
        Item::Seq(vec![
            Item::Alt(vec![
                Item::Rule("declared_angle_builtin_type"),
                Item::Seq(vec![
                    Item::Rule("named_type"),
                    Item::Rule("declared_angle_arguments"),
                ]),
            ]),
            Item::Opt(Box::new(Item::Term(term(Class::Tag(TokenTag::Question), false)))),
        ]),
    ])
}

fn r157_declared_builtin_type() -> Item {
    Item::Alt(vec![
        Item::Seq(vec![
            Item::Term(term(Class::Word("List"), false)),
            Item::Term(term(Class::Tag(TokenTag::LBracket), false)),
            Item::Rule("declared_type_expr"),
            Item::Rule("square_close"),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Word("Map"), false)),
            Item::Term(term(Class::Tag(TokenTag::LBracket), false)),
            Item::Rule("declared_type_expr"),
            Item::Opt(Box::new(Item::Seq(vec![
                Item::Term(term(Class::Tag(TokenTag::Comma), false)),
                Item::Rule("declared_type_expr"),
            ]))),
            Item::Rule("square_close"),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Word("Stream"), false)),
            Item::Term(term(Class::Tag(TokenTag::LBracket), false)),
            Item::Rule("declared_type_expr"),
            Item::Rule("square_close"),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Word("Module"), false)),
            Item::Term(term(Class::Tag(TokenTag::LBracket), false)),
            Item::Rule("declared_type_expr"),
            Item::Rule("square_close"),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Word("Result"), false)),
            Item::Term(term(Class::Tag(TokenTag::LBracket), false)),
            Item::Rule("declared_type_expr"),
            Item::Opt(Box::new(Item::Seq(vec![
                Item::Term(term(Class::Tag(TokenTag::Comma), false)),
                Item::Rule("declared_type_expr"),
            ]))),
            Item::Rule("square_close"),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Word("Union"), false)),
            Item::Term(term(Class::Tag(TokenTag::LBracket), false)),
            Item::Rule("declared_type_expr"),
            Item::Star(Box::new(Item::Seq(vec![
                Item::Term(term(Class::Tag(TokenTag::Comma), false)),
                Item::Rule("declared_type_expr"),
            ]))),
            Item::Rule("square_close"),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Word("NonEmpty"), false)),
            Item::Term(term(Class::Tag(TokenTag::LBracket), false)),
            Item::Rule("declared_type_expr"),
            Item::Rule("square_close"),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Word("Set"), false)),
            Item::Term(term(Class::Tag(TokenTag::LBracket), false)),
            Item::Rule("declared_type_expr"),
            Item::Rule("square_close"),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Word("List"), false)),
            Item::Term(term(Class::Tag(TokenTag::LBracket), false)),
            Item::Rule("declared_angle_close_two"),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Word("Map"), false)),
            Item::Term(term(Class::Tag(TokenTag::LBracket), false)),
            Item::Rule("declared_angle_close_two"),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Word("Map"), false)),
            Item::Term(term(Class::Tag(TokenTag::LBracket), false)),
            Item::Rule("declared_type_expr"),
            Item::Term(term(Class::Tag(TokenTag::Comma), false)),
            Item::Rule("declared_angle_close_two"),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Word("Stream"), false)),
            Item::Term(term(Class::Tag(TokenTag::LBracket), false)),
            Item::Rule("declared_angle_close_two"),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Word("Module"), false)),
            Item::Term(term(Class::Tag(TokenTag::LBracket), false)),
            Item::Rule("declared_angle_close_two"),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Word("Result"), false)),
            Item::Term(term(Class::Tag(TokenTag::LBracket), false)),
            Item::Rule("declared_angle_close_two"),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Word("Result"), false)),
            Item::Term(term(Class::Tag(TokenTag::LBracket), false)),
            Item::Rule("declared_type_expr"),
            Item::Term(term(Class::Tag(TokenTag::Comma), false)),
            Item::Rule("declared_angle_close_two"),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Word("Union"), false)),
            Item::Term(term(Class::Tag(TokenTag::LBracket), false)),
            Item::Star(Box::new(Item::Seq(vec![
                Item::Rule("declared_type_expr"),
                Item::Term(term(Class::Tag(TokenTag::Comma), false)),
            ]))),
            Item::Rule("declared_angle_close_two"),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Word("NonEmpty"), false)),
            Item::Term(term(Class::Tag(TokenTag::LBracket), false)),
            Item::Rule("declared_angle_close_two"),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Word("Set"), false)),
            Item::Term(term(Class::Tag(TokenTag::LBracket), false)),
            Item::Rule("declared_angle_close_two"),
        ]),
    ])
}

fn r158_declared_type_arguments() -> Item {
    Item::Alt(vec![
        Item::Seq(vec![
            Item::Term(term(Class::Tag(TokenTag::LBracket), false)),
            Item::Term(term(Class::Tag(TokenTag::RBracket), false)),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Tag(TokenTag::LBracket), false)),
            Item::Rule("declared_type_expr"),
            Item::Star(Box::new(Item::Seq(vec![
                Item::Term(term(Class::Tag(TokenTag::Comma), false)),
                Item::Rule("declared_type_expr"),
            ]))),
            Item::Rule("square_close"),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Tag(TokenTag::LBracket), false)),
            Item::Star(Box::new(Item::Seq(vec![
                Item::Rule("declared_type_expr"),
                Item::Term(term(Class::Tag(TokenTag::Comma), false)),
            ]))),
            Item::Rule("declared_angle_close_two"),
        ]),
    ])
}

fn r159_declared_angle_builtin_type() -> Item {
    Item::Alt(vec![
        Item::Seq(vec![
            Item::Term(term(Class::Word("List"), false)),
            Item::Term(term(Class::Tag(TokenTag::Lt), false)),
            Item::Rule("declared_type_expr"),
            Item::Term(term(Class::Tag(TokenTag::Gt), false)),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Word("List"), false)),
            Item::Term(term(Class::Tag(TokenTag::Lt), false)),
            Item::Rule("declared_angle_close_two"),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Word("Map"), false)),
            Item::Term(term(Class::Tag(TokenTag::Lt), false)),
            Item::Rule("declared_type_expr"),
            Item::Opt(Box::new(Item::Seq(vec![
                Item::Term(term(Class::Tag(TokenTag::Comma), false)),
                Item::Rule("declared_type_expr"),
            ]))),
            Item::Term(term(Class::Tag(TokenTag::Gt), false)),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Word("Map"), false)),
            Item::Term(term(Class::Tag(TokenTag::Lt), false)),
            Item::Rule("declared_angle_close_two"),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Word("Map"), false)),
            Item::Term(term(Class::Tag(TokenTag::Lt), false)),
            Item::Rule("declared_type_expr"),
            Item::Term(term(Class::Tag(TokenTag::Comma), false)),
            Item::Rule("declared_angle_close_two"),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Word("Stream"), false)),
            Item::Term(term(Class::Tag(TokenTag::Lt), false)),
            Item::Rule("declared_type_expr"),
            Item::Term(term(Class::Tag(TokenTag::Gt), false)),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Word("Stream"), false)),
            Item::Term(term(Class::Tag(TokenTag::Lt), false)),
            Item::Rule("declared_angle_close_two"),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Word("Module"), false)),
            Item::Term(term(Class::Tag(TokenTag::Lt), false)),
            Item::Rule("declared_type_expr"),
            Item::Term(term(Class::Tag(TokenTag::Gt), false)),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Word("Module"), false)),
            Item::Term(term(Class::Tag(TokenTag::Lt), false)),
            Item::Rule("declared_angle_close_two"),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Word("Result"), false)),
            Item::Term(term(Class::Tag(TokenTag::Lt), false)),
            Item::Rule("declared_type_expr"),
            Item::Opt(Box::new(Item::Seq(vec![
                Item::Term(term(Class::Tag(TokenTag::Comma), false)),
                Item::Rule("declared_type_expr"),
            ]))),
            Item::Term(term(Class::Tag(TokenTag::Gt), false)),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Word("Result"), false)),
            Item::Term(term(Class::Tag(TokenTag::Lt), false)),
            Item::Rule("declared_angle_close_two"),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Word("Result"), false)),
            Item::Term(term(Class::Tag(TokenTag::Lt), false)),
            Item::Rule("declared_type_expr"),
            Item::Term(term(Class::Tag(TokenTag::Comma), false)),
            Item::Rule("declared_angle_close_two"),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Word("Union"), false)),
            Item::Term(term(Class::Tag(TokenTag::Lt), false)),
            Item::Rule("declared_type_expr"),
            Item::Star(Box::new(Item::Seq(vec![
                Item::Term(term(Class::Tag(TokenTag::Comma), false)),
                Item::Rule("declared_type_expr"),
            ]))),
            Item::Term(term(Class::Tag(TokenTag::Gt), false)),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Word("Union"), false)),
            Item::Term(term(Class::Tag(TokenTag::Lt), false)),
            Item::Star(Box::new(Item::Seq(vec![
                Item::Rule("declared_type_expr"),
                Item::Term(term(Class::Tag(TokenTag::Comma), false)),
            ]))),
            Item::Rule("declared_angle_close_two"),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Word("NonEmpty"), false)),
            Item::Term(term(Class::Tag(TokenTag::Lt), false)),
            Item::Rule("declared_type_expr"),
            Item::Term(term(Class::Tag(TokenTag::Gt), false)),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Word("NonEmpty"), false)),
            Item::Term(term(Class::Tag(TokenTag::Lt), false)),
            Item::Rule("declared_angle_close_two"),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Word("Set"), false)),
            Item::Term(term(Class::Tag(TokenTag::Lt), false)),
            Item::Rule("declared_type_expr"),
            Item::Term(term(Class::Tag(TokenTag::Gt), false)),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Word("Set"), false)),
            Item::Term(term(Class::Tag(TokenTag::Lt), false)),
            Item::Rule("declared_angle_close_two"),
        ]),
    ])
}

fn r160_declared_angle_arguments() -> Item {
    Item::Alt(vec![
        Item::Seq(vec![
            Item::Term(term(Class::Tag(TokenTag::Lt), false)),
            Item::Rule("declared_type_expr"),
            Item::Star(Box::new(Item::Seq(vec![
                Item::Term(term(Class::Tag(TokenTag::Comma), false)),
                Item::Rule("declared_type_expr"),
            ]))),
            Item::Term(term(Class::Tag(TokenTag::Gt), false)),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Tag(TokenTag::Lt), false)),
            Item::Star(Box::new(Item::Seq(vec![
                Item::Rule("declared_type_expr"),
                Item::Term(term(Class::Tag(TokenTag::Comma), false)),
            ]))),
            Item::Rule("declared_angle_close_two"),
        ]),
    ])
}

fn r161_declared_angle_close_two() -> Item {
    Item::Alt(vec![
        Item::Seq(vec![
            Item::Term(term(Class::Word("List"), false)),
            Item::Term(term(Class::Tag(TokenTag::Lt), false)),
            Item::Rule("declared_type_expr"),
            Item::Term(term(Class::Tag(TokenTag::GtGt), false)),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Word("Map"), false)),
            Item::Term(term(Class::Tag(TokenTag::Lt), false)),
            Item::Rule("declared_type_expr"),
            Item::Opt(Box::new(Item::Seq(vec![
                Item::Term(term(Class::Tag(TokenTag::Comma), false)),
                Item::Rule("declared_type_expr"),
            ]))),
            Item::Term(term(Class::Tag(TokenTag::GtGt), false)),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Word("Stream"), false)),
            Item::Term(term(Class::Tag(TokenTag::Lt), false)),
            Item::Rule("declared_type_expr"),
            Item::Term(term(Class::Tag(TokenTag::GtGt), false)),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Word("Module"), false)),
            Item::Term(term(Class::Tag(TokenTag::Lt), false)),
            Item::Rule("declared_type_expr"),
            Item::Term(term(Class::Tag(TokenTag::GtGt), false)),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Word("Result"), false)),
            Item::Term(term(Class::Tag(TokenTag::Lt), false)),
            Item::Rule("declared_type_expr"),
            Item::Opt(Box::new(Item::Seq(vec![
                Item::Term(term(Class::Tag(TokenTag::Comma), false)),
                Item::Rule("declared_type_expr"),
            ]))),
            Item::Term(term(Class::Tag(TokenTag::GtGt), false)),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Word("Union"), false)),
            Item::Term(term(Class::Tag(TokenTag::Lt), false)),
            Item::Rule("declared_type_expr"),
            Item::Star(Box::new(Item::Seq(vec![
                Item::Term(term(Class::Tag(TokenTag::Comma), false)),
                Item::Rule("declared_type_expr"),
            ]))),
            Item::Term(term(Class::Tag(TokenTag::GtGt), false)),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Word("NonEmpty"), false)),
            Item::Term(term(Class::Tag(TokenTag::Lt), false)),
            Item::Rule("declared_type_expr"),
            Item::Term(term(Class::Tag(TokenTag::GtGt), false)),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Word("Set"), false)),
            Item::Term(term(Class::Tag(TokenTag::Lt), false)),
            Item::Rule("declared_type_expr"),
            Item::Term(term(Class::Tag(TokenTag::GtGt), false)),
        ]),
        Item::Seq(vec![
            Item::Rule("named_type"),
            Item::Term(term(Class::Tag(TokenTag::Lt), false)),
            Item::Rule("declared_type_expr"),
            Item::Star(Box::new(Item::Seq(vec![
                Item::Term(term(Class::Tag(TokenTag::Comma), false)),
                Item::Rule("declared_type_expr"),
            ]))),
            Item::Term(term(Class::Tag(TokenTag::GtGt), false)),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Word("List"), false)),
            Item::Term(term(Class::Tag(TokenTag::LBracket), false)),
            Item::Rule("declared_type_expr"),
            Item::Term(term(Class::Tag(TokenTag::GtGt), false)),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Word("Map"), false)),
            Item::Term(term(Class::Tag(TokenTag::LBracket), false)),
            Item::Rule("declared_type_expr"),
            Item::Opt(Box::new(Item::Seq(vec![
                Item::Term(term(Class::Tag(TokenTag::Comma), false)),
                Item::Rule("declared_type_expr"),
            ]))),
            Item::Term(term(Class::Tag(TokenTag::GtGt), false)),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Word("Stream"), false)),
            Item::Term(term(Class::Tag(TokenTag::LBracket), false)),
            Item::Rule("declared_type_expr"),
            Item::Term(term(Class::Tag(TokenTag::GtGt), false)),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Word("Module"), false)),
            Item::Term(term(Class::Tag(TokenTag::LBracket), false)),
            Item::Rule("declared_type_expr"),
            Item::Term(term(Class::Tag(TokenTag::GtGt), false)),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Word("Result"), false)),
            Item::Term(term(Class::Tag(TokenTag::LBracket), false)),
            Item::Rule("declared_type_expr"),
            Item::Opt(Box::new(Item::Seq(vec![
                Item::Term(term(Class::Tag(TokenTag::Comma), false)),
                Item::Rule("declared_type_expr"),
            ]))),
            Item::Term(term(Class::Tag(TokenTag::GtGt), false)),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Word("Union"), false)),
            Item::Term(term(Class::Tag(TokenTag::LBracket), false)),
            Item::Rule("declared_type_expr"),
            Item::Star(Box::new(Item::Seq(vec![
                Item::Term(term(Class::Tag(TokenTag::Comma), false)),
                Item::Rule("declared_type_expr"),
            ]))),
            Item::Term(term(Class::Tag(TokenTag::GtGt), false)),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Word("NonEmpty"), false)),
            Item::Term(term(Class::Tag(TokenTag::LBracket), false)),
            Item::Rule("declared_type_expr"),
            Item::Term(term(Class::Tag(TokenTag::GtGt), false)),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Word("Set"), false)),
            Item::Term(term(Class::Tag(TokenTag::LBracket), false)),
            Item::Rule("declared_type_expr"),
            Item::Term(term(Class::Tag(TokenTag::GtGt), false)),
        ]),
        Item::Seq(vec![
            Item::Rule("named_type"),
            Item::Term(term(Class::Tag(TokenTag::LBracket), false)),
            Item::Rule("declared_type_expr"),
            Item::Star(Box::new(Item::Seq(vec![
                Item::Term(term(Class::Tag(TokenTag::Comma), false)),
                Item::Rule("declared_type_expr"),
            ]))),
            Item::Term(term(Class::Tag(TokenTag::GtGt), false)),
        ]),
    ])
}

fn r162_conversion_type() -> Item {
    Item::Alt(vec![
        Item::Rule("conversion_callable_type"),
        Item::Seq(vec![
            Item::Alt(vec![
                Item::Rule("builtin_type"),
                Item::Rule("named_type"),
            ]),
            Item::Opt(Box::new(Item::Rule("type_arguments"))),
            Item::Opt(Box::new(Item::Term(term(Class::Tag(TokenTag::Question), false)))),
        ]),
        Item::Seq(vec![
            Item::Rule("angle_builtin_type"),
            Item::Opt(Box::new(Item::Term(term(Class::Tag(TokenTag::Question), false)))),
        ]),
    ])
}

fn r163_conversion_callable_type() -> Item {
    Item::Alt(vec![
        Item::Seq(vec![
            Item::Term(term(Class::Keyword(Keyword::Proc), false)),
            Item::Seq(vec![
                Item::Term(term(Class::Tag(TokenTag::LParen), false)),
                Item::Rule("parameters"),
                Item::Term(term(Class::Tag(TokenTag::RParen), false)),
            ]),
            Item::Opt(Box::new(Item::Rule("effects"))),
            Item::Seq(vec![
                Item::Term(term(Class::Tag(TokenTag::Arrow), false)),
                Item::Rule("conversion_type"),
            ]),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Keyword(Keyword::Pure), false)),
            Item::Seq(vec![
                Item::Term(term(Class::Tag(TokenTag::LParen), false)),
                Item::Rule("parameters"),
                Item::Term(term(Class::Tag(TokenTag::RParen), false)),
            ]),
            Item::Seq(vec![
                Item::Term(term(Class::Tag(TokenTag::Arrow), false)),
                Item::Rule("conversion_type"),
            ]),
        ]),
    ])
}

fn r164_run_statement() -> Item {
    Item::Seq(vec![
        Item::Not(vec![vec![term(Class::Keyword(Keyword::Run), false), term(Class::Tag(TokenTag::Equals), false)], vec![term(Class::Keyword(Keyword::Run), false), term(Class::Tag(TokenTag::Plus), false), term(Class::Tag(TokenTag::Equals), true)], vec![term(Class::Keyword(Keyword::Run), false), term(Class::Tag(TokenTag::Minus), false), term(Class::Tag(TokenTag::Equals), true)], vec![term(Class::Keyword(Keyword::Run), false), term(Class::Tag(TokenTag::Star), false), term(Class::Tag(TokenTag::Equals), true)], vec![term(Class::Keyword(Keyword::Run), false), term(Class::Tag(TokenTag::Slash), false), term(Class::Tag(TokenTag::Equals), true)], vec![term(Class::Keyword(Keyword::Run), false), term(Class::Tag(TokenTag::Percent), false), term(Class::Tag(TokenTag::Equals), true)]]),
        Item::Rule("run_form"),
        Item::Opt(Box::new(Item::Term(term(Class::Tag(TokenTag::Question), false)))),
        Item::Star(Box::new(Item::Seq(vec![
            Item::Term(term(Class::Tag(TokenTag::PipeGt), false)),
            Item::Rule("pipe_stage"),
        ]))),
    ])
}

fn r165_named_command() -> Item {
    Item::Alt(vec![
        Item::Seq(vec![
            Item::Not(vec![vec![term(Class::Word("tempdir"), false), term(Class::Tag(TokenTag::Ident), false), term(Class::Word("at"), false)], vec![term(Class::Word("exit"), false)], vec![term(Class::Word("fail"), false)], vec![term(Class::Word("test"), false), term(Class::Tag(TokenTag::Ident), false)], vec![term(Class::Word("test"), false), term(Class::Tag(TokenTag::ProcIdent), false)]]),
            Item::NameStatement(NameStatementForm::ProcCommand),
            Item::Seq(vec![
                Item::Term(term(Class::Name, false)),
                Item::Star(Box::new(Item::Seq(vec![
                    Item::Term(term(Class::Tag(TokenTag::Dot), false)),
                    Item::Term(term(Class::Name, false)),
                ]))),
                Item::Not(vec![vec![term(Class::Tag(TokenTag::Dot), false)], vec![term(Class::Tag(TokenTag::Equals), false)]]),
                Item::Opt(Box::new(Item::Seq(vec![
                    Item::Rule("command_argument"),
                    Item::Star(Box::new(Item::Rule("command_argument"))),
                ]))),
            ]),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Word("exit"), false)),
            Item::Peek(vec![vec![term(Class::Tag(TokenTag::Newline), false)], vec![term(Class::Tag(TokenTag::Semicolon), false)], vec![term(Class::Tag(TokenTag::RBrace), false)]]),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Word("fail"), false)),
            Item::Peek(vec![vec![term(Class::Tag(TokenTag::Newline), false)], vec![term(Class::Tag(TokenTag::Semicolon), false)], vec![term(Class::Tag(TokenTag::RBrace), false)], vec![term(Class::Tag(TokenTag::Comma), true)]]),
        ]),
    ])
}

fn r166_print_statement() -> Item {
    Item::Seq(vec![
        Item::NameStatement(NameStatementForm::Command),
        Item::Seq(vec![
            Item::Alt(vec![
                Item::Term(term(Class::Word("print"), false)),
                Item::Term(term(Class::Word("eprint"), false)),
            ]),
            Item::Not(vec![vec![term(Class::Tag(TokenTag::Equals), false)]]),
            Item::Opt(Box::new(Item::Seq(vec![
                Item::Not(vec![vec![term(Class::Keyword(Keyword::When), false)], vec![term(Class::Keyword(Keyword::Unless), false)]]),
                Item::Rule("command_argument"),
                Item::Star(Box::new(Item::Seq(vec![
                    Item::Not(vec![vec![term(Class::Keyword(Keyword::When), false)], vec![term(Class::Keyword(Keyword::Unless), false)]]),
                    Item::Rule("command_argument"),
                ]))),
            ]))),
            Item::Opt(Box::new(Item::Term(term(Class::Tag(TokenTag::Question), false)))),
            Item::Opt(Box::new(Item::Rule("postfix_guard"))),
        ]),
    ])
}

fn r167_env_assignment() -> Item {
    Item::Seq(vec![
        Item::Term(term(Class::Tag(TokenTag::Ident), false)),
        Item::Term(term(Class::Tag(TokenTag::Equals), false)),
        Item::Rule("command_argument"),
    ])
}

fn r168_command_argument() -> Item {
    Item::Alt(vec![
        Item::Rule("call_argument_chain"),
        Item::Seq(vec![
            Item::Term(term(Class::Tag(TokenTag::At), false)),
            Item::Alt(vec![
                Item::Term(term(Class::Tag(TokenTag::Ident), true)),
                Item::Term(term(Class::Tag(TokenTag::GlobString), true)),
                Item::Seq(vec![
                    Item::Term(term(Class::Tag(TokenTag::LParen), true)),
                    Item::Rule("expression"),
                    Item::Term(term(Class::Tag(TokenTag::RParen), false)),
                ]),
            ]),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Tag(TokenTag::LParen), false)),
            Item::Rule("expression"),
            Item::Term(term(Class::Tag(TokenTag::RParen), false)),
        ]),
        Item::Seq(vec![
            Item::Alt(vec![
                Item::Term(term(Class::Tag(TokenTag::PathString), false)),
                Item::Term(term(Class::Tag(TokenTag::GlobString), false)),
                Item::Term(term(Class::Tag(TokenTag::EnvString), false)),
                Item::Term(term(Class::Tag(TokenTag::PathFmtString), false)),
                Item::Term(term(Class::Tag(TokenTag::FmtString), false)),
            ]),
            Item::Star(Box::new(Item::Rule("glued_postfix"))),
            Item::Not(vec![vec![term(Class::Tag(TokenTag::Dot), true), term(Class::Member, false)], vec![term(Class::Tag(TokenTag::Question), true), term(Class::Tag(TokenTag::Dot), true), term(Class::Member, false)], vec![term(Class::Tag(TokenTag::LBracket), true)], vec![term(Class::Tag(TokenTag::Question), true), term(Class::Tag(TokenTag::LBracket), true)], vec![term(Class::Tag(TokenTag::LParen), true)], vec![term(Class::Tag(TokenTag::Question), true)]]),
        ]),
        Item::Rule("word"),
    ])
}

fn r169_call_argument_chain() -> Item {
    Item::Alt(vec![
        Item::Rule("codec_schema_argument"),
        Item::Seq(vec![
            Item::Not(vec![vec![term(Class::Word("codec"), false), term(Class::Tag(TokenTag::Dot), true), term(Class::Word("decode_as"), true), term(Class::Tag(TokenTag::LParen), true)], vec![term(Class::Word("codec"), false), term(Class::Tag(TokenTag::Dot), true), term(Class::Word("read_as"), true), term(Class::Tag(TokenTag::LParen), true)]]),
            Item::Alt(vec![
                Item::Term(term(Class::Tag(TokenTag::Ident), false)),
                Item::Term(term(Class::Tag(TokenTag::String), false)),
            ]),
            Item::Star(Box::new(Item::Seq(vec![
                Item::Opt(Box::new(Item::Term(term(Class::Tag(TokenTag::Question), true)))),
                Item::Term(term(Class::Tag(TokenTag::Dot), true)),
                Item::Term(term(Class::Label, true)),
            ]))),
            Item::Alt(vec![
                Item::Seq(vec![
                    Item::Term(term(Class::Tag(TokenTag::LParen), true)),
                    Item::Rule("call_arguments"),
                    Item::Term(term(Class::Tag(TokenTag::RParen), false)),
                ]),
                Item::Seq(vec![
                    Item::Opt(Box::new(Item::Term(term(Class::Tag(TokenTag::Question), true)))),
                    Item::Term(term(Class::Tag(TokenTag::LBracket), true)),
                    Item::Rule("index"),
                    Item::Term(term(Class::Tag(TokenTag::RBracket), false)),
                ]),
            ]),
            Item::Star(Box::new(Item::Rule("glued_postfix"))),
            Item::Not(vec![vec![term(Class::Tag(TokenTag::Dot), true), term(Class::Member, false)], vec![term(Class::Tag(TokenTag::Question), true), term(Class::Tag(TokenTag::Dot), true), term(Class::Member, false)], vec![term(Class::Tag(TokenTag::LBracket), true)], vec![term(Class::Tag(TokenTag::Question), true), term(Class::Tag(TokenTag::LBracket), true)], vec![term(Class::Tag(TokenTag::LParen), true)], vec![term(Class::Tag(TokenTag::Question), true)]]),
        ]),
    ])
}

fn r170_codec_schema_argument() -> Item {
    Item::Seq(vec![
        Item::Alt(vec![
            Item::Seq(vec![
                Item::Term(term(Class::Word("codec"), false)),
                Item::Term(term(Class::Tag(TokenTag::Dot), true)),
                Item::Term(term(Class::Word("decode_as"), true)),
                Item::Term(term(Class::Tag(TokenTag::LParen), true)),
                Item::Group(Box::new(Item::Seq(vec![
                    Item::Seq(vec![
                        Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
                        Item::Not(vec![vec![term(Class::Tag(TokenTag::At), false)], vec![term(Class::Tag(TokenTag::Dot), false)]]),
                        Item::Opt(Box::new(Item::Seq(vec![
                            Item::Term(term(Class::Word("format"), false)),
                            Item::Term(term(Class::Tag(TokenTag::Colon), false)),
                            Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
                        ]))),
                        Item::Rule("expression_item"),
                        Item::Term(term(Class::Tag(TokenTag::Comma), false)),
                    ]),
                    Item::Seq(vec![
                        Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
                        Item::Not(vec![vec![term(Class::Tag(TokenTag::At), false)], vec![term(Class::Tag(TokenTag::Dot), false)]]),
                        Item::Opt(Box::new(Item::Seq(vec![
                            Item::Term(term(Class::Word("text"), false)),
                            Item::Term(term(Class::Tag(TokenTag::Colon), false)),
                            Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
                        ]))),
                        Item::Rule("expression_item"),
                        Item::Term(term(Class::Tag(TokenTag::Comma), false)),
                    ]),
                    Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
                    Item::Rule("type_expr"),
                    Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
                ]))),
                Item::Term(term(Class::Tag(TokenTag::RParen), false)),
            ]),
            Item::Seq(vec![
                Item::Term(term(Class::Word("codec"), false)),
                Item::Term(term(Class::Tag(TokenTag::Dot), true)),
                Item::Term(term(Class::Word("read_as"), true)),
                Item::Term(term(Class::Tag(TokenTag::LParen), true)),
                Item::Group(Box::new(Item::Seq(vec![
                    Item::Seq(vec![
                        Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
                        Item::Not(vec![vec![term(Class::Tag(TokenTag::At), false)], vec![term(Class::Tag(TokenTag::Dot), false)]]),
                        Item::Opt(Box::new(Item::Seq(vec![
                            Item::Term(term(Class::Word("format"), false)),
                            Item::Term(term(Class::Tag(TokenTag::Colon), false)),
                            Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
                        ]))),
                        Item::Rule("expression_item"),
                        Item::Term(term(Class::Tag(TokenTag::Comma), false)),
                    ]),
                    Item::Seq(vec![
                        Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
                        Item::Not(vec![vec![term(Class::Tag(TokenTag::At), false)], vec![term(Class::Tag(TokenTag::Dot), false)]]),
                        Item::Opt(Box::new(Item::Seq(vec![
                            Item::Term(term(Class::Word("path"), false)),
                            Item::Term(term(Class::Tag(TokenTag::Colon), false)),
                            Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
                        ]))),
                        Item::Rule("expression_item"),
                        Item::Term(term(Class::Tag(TokenTag::Comma), false)),
                    ]),
                    Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
                    Item::Rule("type_expr"),
                    Item::Star(Box::new(Item::Term(term(Class::Tag(TokenTag::Newline), false)))),
                ]))),
                Item::Term(term(Class::Tag(TokenTag::RParen), false)),
            ]),
        ]),
        Item::Star(Box::new(Item::Rule("glued_postfix"))),
        Item::Not(vec![vec![term(Class::Tag(TokenTag::Dot), true), term(Class::Member, false)], vec![term(Class::Tag(TokenTag::Question), true), term(Class::Tag(TokenTag::Dot), true), term(Class::Member, false)], vec![term(Class::Tag(TokenTag::LBracket), true)], vec![term(Class::Tag(TokenTag::Question), true), term(Class::Tag(TokenTag::LBracket), true)], vec![term(Class::Tag(TokenTag::LParen), true)], vec![term(Class::Tag(TokenTag::Question), true)]]),
    ])
}

fn r171_glued_postfix() -> Item {
    Item::Alt(vec![
        Item::Seq(vec![
            Item::Term(term(Class::Tag(TokenTag::Dot), true)),
            Item::Rule("member_access"),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Tag(TokenTag::Question), true)),
            Item::Term(term(Class::Tag(TokenTag::Dot), true)),
            Item::Rule("member_access"),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Tag(TokenTag::LBracket), true)),
            Item::Rule("index"),
            Item::Term(term(Class::Tag(TokenTag::RBracket), false)),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Tag(TokenTag::Question), true)),
            Item::Term(term(Class::Tag(TokenTag::LBracket), true)),
            Item::Rule("index"),
            Item::Term(term(Class::Tag(TokenTag::RBracket), false)),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Tag(TokenTag::LParen), true)),
            Item::Rule("call_arguments"),
            Item::Term(term(Class::Tag(TokenTag::RParen), false)),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Tag(TokenTag::Question), true)),
        ]),
    ])
}

fn r172_word() -> Item {
    Item::Seq(vec![
        Item::WordStart,
        Item::Seq(vec![
            Item::Alt(vec![
                Item::Seq(vec![
                    Item::Not(vec![vec![term(Class::Tag(TokenTag::PathString), false)], vec![term(Class::Tag(TokenTag::GlobString), false)], vec![term(Class::Tag(TokenTag::EnvString), false)], vec![term(Class::Tag(TokenTag::PathFmtString), false)], vec![term(Class::Tag(TokenTag::FmtString), false)]]),
                    Item::Term(term(Class::WordPart(false), false)),
                ]),
                Item::Term(term(Class::Tag(TokenTag::String), false)),
                Item::Rule("dollar_name"),
                Item::Seq(vec![
                    Item::Term(term(Class::Tag(TokenTag::DollarLBrace), false)),
                    Item::Rule("expression"),
                    Item::Term(term(Class::Tag(TokenTag::RBrace), false)),
                ]),
            ]),
            Item::Star(Box::new(Item::Alt(vec![
                Item::Term(term(Class::WordPart(false), true)),
                Item::Term(term(Class::Tag(TokenTag::String), true)),
                Item::Seq(vec![
                    Item::Term(term(Class::Tag(TokenTag::DollarIdent), true)),
                    Item::Star(Box::new(Item::Rule("dollar_suffix"))),
                ]),
                Item::Seq(vec![
                    Item::Term(term(Class::Tag(TokenTag::DollarLBrace), true)),
                    Item::Rule("expression"),
                    Item::Term(term(Class::Tag(TokenTag::RBrace), false)),
                ]),
            ]))),
            Item::Not(vec![vec![term(Class::WordPart(false), true)], vec![term(Class::Tag(TokenTag::String), true)], vec![term(Class::Tag(TokenTag::DollarIdent), true)], vec![term(Class::Tag(TokenTag::DollarLBrace), true)], vec![term(Class::Tag(TokenTag::LParen), true)]]),
        ]),
    ])
}

fn r173_dollar_name() -> Item {
    Item::Seq(vec![
        Item::Term(term(Class::Tag(TokenTag::DollarIdent), false)),
        Item::Star(Box::new(Item::Rule("dollar_suffix"))),
    ])
}

fn r174_dollar_suffix() -> Item {
    Item::Alt(vec![
        Item::Seq(vec![
            Item::Term(term(Class::Tag(TokenTag::Dot), true)),
            Item::Term(term(Class::Label, true)),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Tag(TokenTag::LParen), true)),
            Item::Rule("call_arguments"),
            Item::Term(term(Class::Tag(TokenTag::RParen), false)),
        ]),
    ])
}

fn r175_run_form() -> Item {
    Item::Seq(vec![
        Item::Rule("run_segment"),
        Item::Star(Box::new(Item::Seq(vec![
            Item::Term(term(Class::Tag(TokenTag::Pipe), false)),
            Item::Rule("run_segment"),
        ]))),
    ])
}

fn r176_run_end() -> Item {
    Item::Peek(vec![vec![term(Class::Tag(TokenTag::Newline), false)], vec![term(Class::Tag(TokenTag::Semicolon), false)], vec![term(Class::Tag(TokenTag::RBrace), false)], vec![term(Class::Tag(TokenTag::Question), false)], vec![term(Class::Tag(TokenTag::LBrace), false)], vec![term(Class::Tag(TokenTag::PipeGt), false)], vec![term(Class::GroupedEnd(false), false)]])
}

fn r177_run_segment() -> Item {
    Item::Seq(vec![
        Item::Term(term(Class::Keyword(Keyword::Run), false)),
        Item::Alt(vec![
            Item::Seq(vec![
                Item::Term(term(Class::Tag(TokenTag::Dot), true)),
                Item::Rule("run_member"),
            ]),
            Item::Seq(vec![
                Item::Not(vec![vec![term(Class::Tag(TokenTag::Dot), true)]]),
                Item::Not(vec![vec![term(Class::Tag(TokenTag::RParen), false)], vec![term(Class::Tag(TokenTag::RBracket), false)], vec![term(Class::Tag(TokenTag::RBrace), false)], vec![term(Class::Tag(TokenTag::Comma), false)], vec![term(Class::Tag(TokenTag::Semicolon), false)], vec![term(Class::Tag(TokenTag::Newline), false)], vec![term(Class::Tag(TokenTag::EqEq), false)], vec![term(Class::Tag(TokenTag::BangEq), false)], vec![term(Class::Tag(TokenTag::QuestionQuestion), false)], vec![term(Class::Tag(TokenTag::Question), false)], vec![term(Class::Tag(TokenTag::PipeGt), false)], vec![term(Class::Tag(TokenTag::Plus), false)], vec![term(Class::Tag(TokenTag::Star), false)], vec![term(Class::Tag(TokenTag::Percent), false)], vec![term(Class::Tag(TokenTag::Lt), false)], vec![term(Class::Tag(TokenTag::Gt), false)], vec![term(Class::Tag(TokenTag::Le), false)], vec![term(Class::Tag(TokenTag::Ge), false)], vec![term(Class::Keyword(Keyword::And), false)], vec![term(Class::Keyword(Keyword::Or), false)]]),
            ]),
        ]),
        Item::Opt(Box::new(Item::Rule("run_options"))),
        Item::Not(vec![vec![term(Class::Tag(TokenTag::Minus), false), term(Class::Tag(TokenTag::Minus), true), term(Class::Word("timeout"), false)], vec![term(Class::Tag(TokenTag::Minus), false), term(Class::Tag(TokenTag::Minus), true), term(Class::Word("cpumax"), false)], vec![term(Class::Tag(TokenTag::Minus), false), term(Class::Tag(TokenTag::Minus), true), term(Class::Word("accept"), false)]]),
        Item::Alt(vec![
            Item::Not(vec![vec![term(Class::Tag(TokenTag::Minus), false), term(Class::Tag(TokenTag::Minus), true)]]),
            Item::Peek(vec![vec![term(Class::Tag(TokenTag::Minus), false), term(Class::Tag(TokenTag::Minus), true), term(Class::Tag(TokenTag::Ident), false)]]),
        ]),
        Item::Star(Box::new(Item::Rule("env_assignment"))),
        Item::Alt(vec![
            Item::Seq(vec![
                Item::Term(term(Class::Tag(TokenTag::LParen), false)),
                Item::Term(term(Class::Tag(TokenTag::Newline), false)),
                Item::Rule("command_argument"),
                Item::Star(Box::new(Item::Alt(vec![
                    Item::Term(term(Class::Tag(TokenTag::Newline), false)),
                    Item::Rule("redirection"),
                    Item::Seq(vec![
                        Item::Not(vec![vec![term(Class::Tag(TokenTag::RParen), false)]]),
                        Item::Rule("run_argument"),
                    ]),
                ]))),
                Item::Term(term(Class::Tag(TokenTag::RParen), false)),
            ]),
            Item::Seq(vec![
                Item::Rule("run_argument"),
                Item::Star(Box::new(Item::Alt(vec![
                    Item::Rule("redirection"),
                    Item::Rule("run_argument"),
                ]))),
            ]),
        ]),
    ])
}

fn r178_run_options() -> Item {
    Item::Alt(vec![
        Item::Seq(vec![
            Item::Rule("timeout_option"),
        ]),
        Item::Seq(vec![
            Item::Rule("timeout_option"),
            Item::Rule("cpumax_option"),
        ]),
        Item::Seq(vec![
            Item::Rule("timeout_option"),
            Item::Rule("cpumax_option"),
            Item::Rule("accept_option"),
        ]),
        Item::Seq(vec![
            Item::Rule("timeout_option"),
            Item::Rule("accept_option"),
        ]),
        Item::Seq(vec![
            Item::Rule("timeout_option"),
            Item::Rule("accept_option"),
            Item::Rule("cpumax_option"),
        ]),
        Item::Seq(vec![
            Item::Rule("cpumax_option"),
        ]),
        Item::Seq(vec![
            Item::Rule("cpumax_option"),
            Item::Rule("timeout_option"),
        ]),
        Item::Seq(vec![
            Item::Rule("cpumax_option"),
            Item::Rule("timeout_option"),
            Item::Rule("accept_option"),
        ]),
        Item::Seq(vec![
            Item::Rule("cpumax_option"),
            Item::Rule("accept_option"),
        ]),
        Item::Seq(vec![
            Item::Rule("cpumax_option"),
            Item::Rule("accept_option"),
            Item::Rule("timeout_option"),
        ]),
        Item::Seq(vec![
            Item::Rule("accept_option"),
        ]),
        Item::Seq(vec![
            Item::Rule("accept_option"),
            Item::Rule("timeout_option"),
        ]),
        Item::Seq(vec![
            Item::Rule("accept_option"),
            Item::Rule("timeout_option"),
            Item::Rule("cpumax_option"),
        ]),
        Item::Seq(vec![
            Item::Rule("accept_option"),
            Item::Rule("cpumax_option"),
        ]),
        Item::Seq(vec![
            Item::Rule("accept_option"),
            Item::Rule("cpumax_option"),
            Item::Rule("timeout_option"),
        ]),
    ])
}

fn r179_timeout_option() -> Item {
    Item::Seq(vec![
        Item::Term(term(Class::Tag(TokenTag::Minus), false)),
        Item::Term(term(Class::Tag(TokenTag::Minus), true)),
        Item::Term(term(Class::Word("timeout"), false)),
        Item::Term(term(Class::Tag(TokenTag::Equals), false)),
        Item::Rule("run_option_value"),
    ])
}

fn r180_cpumax_option() -> Item {
    Item::Seq(vec![
        Item::Term(term(Class::Tag(TokenTag::Minus), false)),
        Item::Term(term(Class::Tag(TokenTag::Minus), true)),
        Item::Term(term(Class::Word("cpumax"), false)),
        Item::Term(term(Class::Tag(TokenTag::Equals), false)),
        Item::Rule("run_option_value"),
    ])
}

fn r181_accept_option() -> Item {
    Item::Seq(vec![
        Item::Term(term(Class::Tag(TokenTag::Minus), false)),
        Item::Term(term(Class::Tag(TokenTag::Minus), true)),
        Item::Term(term(Class::Word("accept"), false)),
        Item::Term(term(Class::Tag(TokenTag::Equals), false)),
        Item::Rule("run_option_value"),
    ])
}

fn r182_run_member() -> Item {
    Item::Alt(vec![
        Item::Term(term(Class::Word("status"), true)),
        Item::Term(term(Class::Word("text"), true)),
        Item::Term(term(Class::Word("bytes"), true)),
        Item::Seq(vec![
            Item::Term(term(Class::Word("capture"), true)),
            Item::Term(term(Class::Tag(TokenTag::Minus), false)),
            Item::Term(term(Class::Tag(TokenTag::Minus), true)),
            Item::Term(term(Class::Word("text"), true)),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Word("capture"), true)),
            Item::Term(term(Class::Tag(TokenTag::Minus), false)),
            Item::Term(term(Class::Tag(TokenTag::Minus), true)),
            Item::Term(term(Class::Word("bytes"), true)),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Keyword(Keyword::Stream), true)),
            Item::Term(term(Class::Tag(TokenTag::Minus), false)),
            Item::Term(term(Class::Tag(TokenTag::Minus), true)),
            Item::Term(term(Class::Word("text"), true)),
        ]),
        Item::Seq(vec![
            Item::Term(term(Class::Keyword(Keyword::Stream), true)),
            Item::Term(term(Class::Tag(TokenTag::Minus), false)),
            Item::Term(term(Class::Tag(TokenTag::Minus), true)),
            Item::Term(term(Class::Word("bytes"), true)),
        ]),
    ])
}

fn r183_run_option_value() -> Item {
    Item::Alt(vec![
        Item::Rule("codec_schema_argument"),
        Item::Term(term(Class::Tag(TokenTag::Int), false)),
        Item::Term(term(Class::Tag(TokenTag::Duration), false)),
        Item::Seq(vec![
            Item::Term(term(Class::Tag(TokenTag::Ident), false)),
            Item::Not(vec![vec![term(Class::Tag(TokenTag::Dot), true)], vec![term(Class::Tag(TokenTag::LParen), true)], vec![term(Class::Tag(TokenTag::LBracket), true)]]),
        ]),
        Item::Seq(vec![
            Item::Not(vec![vec![term(Class::Word("codec"), false), term(Class::Tag(TokenTag::Dot), true), term(Class::Word("decode_as"), true), term(Class::Tag(TokenTag::LParen), true)], vec![term(Class::Word("codec"), false), term(Class::Tag(TokenTag::Dot), true), term(Class::Word("read_as"), true), term(Class::Tag(TokenTag::LParen), true)]]),
            Item::Term(term(Class::Tag(TokenTag::Ident), false)),
            Item::Peek(vec![vec![term(Class::Tag(TokenTag::Dot), true)], vec![term(Class::Tag(TokenTag::LParen), true)], vec![term(Class::Tag(TokenTag::LBracket), true)]]),
            Item::Plus(Box::new(Item::Rule("glued_postfix"))),
            Item::Not(vec![vec![term(Class::Tag(TokenTag::Dot), true), term(Class::Member, false)], vec![term(Class::Tag(TokenTag::Question), true), term(Class::Tag(TokenTag::Dot), true), term(Class::Member, false)], vec![term(Class::Tag(TokenTag::LBracket), true)], vec![term(Class::Tag(TokenTag::Question), true), term(Class::Tag(TokenTag::LBracket), true)], vec![term(Class::Tag(TokenTag::LParen), true)], vec![term(Class::Tag(TokenTag::Question), true)]]),
        ]),
        Item::Seq(vec![
            Item::Not(vec![vec![term(Class::Tag(TokenTag::Int), false)], vec![term(Class::Tag(TokenTag::Duration), false)], vec![term(Class::Tag(TokenTag::Ident), false)]]),
            Item::Rule("primary"),
            Item::Star(Box::new(Item::Rule("glued_postfix"))),
            Item::Not(vec![vec![term(Class::Tag(TokenTag::Dot), true), term(Class::Member, false)], vec![term(Class::Tag(TokenTag::Question), true), term(Class::Tag(TokenTag::Dot), true), term(Class::Member, false)], vec![term(Class::Tag(TokenTag::LBracket), true)], vec![term(Class::Tag(TokenTag::Question), true), term(Class::Tag(TokenTag::LBracket), true)], vec![term(Class::Tag(TokenTag::LParen), true)], vec![term(Class::Tag(TokenTag::Question), true)]]),
        ]),
    ])
}

fn r184_run_argument() -> Item {
    Item::Seq(vec![
        Item::Not(vec![vec![term(Class::Tag(TokenTag::LBrace), false)], vec![term(Class::Tag(TokenTag::Gt), false)], vec![term(Class::Tag(TokenTag::GtGt), false)], vec![term(Class::Tag(TokenTag::Lt), false)], vec![term(Class::Tag(TokenTag::ErrorGt), false)], vec![term(Class::Tag(TokenTag::ErrorGtGt), false)], vec![term(Class::Word("2"), false), term(Class::Tag(TokenTag::Gt), true)], vec![term(Class::Word("2"), false), term(Class::Tag(TokenTag::GtGt), true)]]),
        Item::Rule("command_argument"),
    ])
}

fn r185_redirection() -> Item {
    Item::Seq(vec![
        Item::Alt(vec![
            Item::Term(term(Class::Tag(TokenTag::Gt), false)),
            Item::Term(term(Class::Tag(TokenTag::GtGt), false)),
            Item::Term(term(Class::Tag(TokenTag::Lt), false)),
            Item::Seq(vec![
                Item::Term(term(Class::Word("2"), false)),
                Item::Term(term(Class::Tag(TokenTag::Gt), true)),
            ]),
            Item::Seq(vec![
                Item::Term(term(Class::Word("2"), false)),
                Item::Term(term(Class::Tag(TokenTag::GtGt), true)),
            ]),
            Item::Seq(vec![
                Item::Term(term(Class::Tag(TokenTag::Gt), false)),
                Item::Term(term(Class::Tag(TokenTag::Amp), false)),
            ]),
            Item::Seq(vec![
                Item::Term(term(Class::Tag(TokenTag::Lt), false)),
                Item::Term(term(Class::Tag(TokenTag::Amp), false)),
            ]),
        ]),
        Item::Alt(vec![
            Item::Seq(vec![
                Item::Term(term(Class::Tag(TokenTag::Bytes), false)),
                Item::Star(Box::new(Item::Rule("glued_postfix"))),
                Item::Not(vec![vec![term(Class::Tag(TokenTag::Dot), true), term(Class::Member, false)], vec![term(Class::Tag(TokenTag::Question), true), term(Class::Tag(TokenTag::Dot), true), term(Class::Member, false)], vec![term(Class::Tag(TokenTag::LBracket), true)], vec![term(Class::Tag(TokenTag::Question), true), term(Class::Tag(TokenTag::LBracket), true)], vec![term(Class::Tag(TokenTag::LParen), true)], vec![term(Class::Tag(TokenTag::Question), true)]]),
            ]),
            Item::Seq(vec![
                Item::Not(vec![vec![term(Class::Tag(TokenTag::Bytes), false)]]),
                Item::Rule("command_argument"),
            ]),
        ]),
    ])
}
